param(
    [Parameter(Mandatory)][string]$AssetDirectory,
    [Parameter(Mandatory)][string]$Version,
    [Parameter(Mandatory)][string]$Revision
)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'package-release-evidence.ps1')
$current = '27.2.1'
$target = 'aarch64-apple-darwin'
$platform = Get-P4kxPlatform -Target $target
& (Join-Path $PSScriptRoot 'test-macos-hosted-merge.ps1') -Directory $AssetDirectory -Version $Version -Target $target
$proofPath = Join-Path $AssetDirectory "$(Get-P4kxAssetPrefix $platform $Version)-runtime.json"
$validator = Join-Path $PSScriptRoot 'check-release-matrix.ps1'
$devicePath = Join-Path $AssetDirectory 'native-device-fixture.json'
$extensionPath = Join-Path $AssetDirectory "p4kx_importer-$Version.zip"
if (Test-Path -LiteralPath $extensionPath) { throw 'The fixture needs its own Blender extension ZIP path.' }
$nativeValidation = @{
    AssetDirectory=$AssetDirectory; Version=$Version; Revision=$Revision
}
$original = Get-Content -LiteralPath $proofPath -Raw

function Invoke-MacosEvidenceFixture {
    param([hashtable]$Arguments)
    & $validator @Arguments | Out-Null
    $runtime = Get-Content -LiteralPath $proofPath -Raw | ConvertFrom-Json
    $records = Get-Content -LiteralPath $devicePath -Raw | ConvertFrom-Json -NoEnumerate
    $extension = Get-P4kxReleaseBlenderExtension $AssetDirectory $Version
    $extensionHash = (Get-FileHash -LiteralPath $extension -Algorithm SHA256).Hash.ToLowerInvariant()
    Assert-P4kxMacosReleaseDevices $runtime $platform $current $records $extensionHash
}

function Assert-RejectedMacosEvidence {
    param([hashtable]$Arguments, [string]$ExpectedError)
    try { Invoke-MacosEvidenceFixture $Arguments } catch {
        if ($_.Exception.Message -cnotmatch $ExpectedError) { throw }
        return
    }
    throw "Release preflight accepted invalid macOS evidence: $ExpectedError"
}

function Write-MacosFixture {
    param([string]$Json)
    $candidate = $Json | ConvertFrom-Json
    ConvertTo-Json -InputObject @($candidate.macos_devices) -Depth 24 |
        Set-Content -LiteralPath $devicePath -Encoding utf8NoBOM
    $candidate.PSObject.Properties.Remove('macos_devices')
    $candidate | ConvertTo-Json -Depth 24 | Set-Content -LiteralPath $proofPath -Encoding utf8NoBOM
}

function New-BlenderFixture([string]$OsVersion, [string]$ExtensionHash) {
    return @{
        scope='native-blender-synthetic'; revision=$Revision; os_version=$OsVersion; cpu='arm64'
        blender_version='5.2.3'; blender_sha256=('b' * 64); extension_sha256=$ExtensionHash
        extension_install='success'; installed_import='success'
    }
}

try {
    'synthetic Blender extension' | Set-Content -LiteralPath $extensionPath -Encoding utf8NoBOM
    $extensionHash = (Get-FileHash -LiteralPath $extensionPath -Algorithm SHA256).Hash.ToLowerInvariant()
    '[]' | Set-Content -LiteralPath $devicePath -Encoding utf8NoBOM
    Assert-RejectedMacosEvidence $nativeValidation 'distinct minimum and current'
    $proof = $original | ConvertFrom-Json
    $smoke = $proof.package_smokes[0]
    $lifecycle = @{}
    foreach ($name in @(
        'mounted','finder_install','finder_launch','relocated','symlink_launch','upgrade',
        'uninstalled','profile_preserved','quarantine_gatekeeper'
    )) { $lifecycle[$name] = 'success' }
    $desktop = @{}
    foreach ($name in @(
        'core_audio','no_audio_device','clipboard','open_save_dialogs','command_shortcuts',
        'cancelled_dialog','permission_denial','unicode_paths','case_sensitive_apfs',
        'case_insensitive_apfs','external_volume','wine_discovery','crossover_discovery',
        'guard_running','guard_stopped','guard_unavailable','protected_aliases'
    )) { $desktop[$name] = 'success' }
    $proof | Add-Member -NotePropertyName macos_devices -NotePropertyValue @(
        @{
            role='minimum'; scope='native-device'; target=$target; revision=$Revision
            archive_sha256=$smoke.archive_sha256; signing_mode=$smoke.signing.mode
            host=$proof.runtime_host; binaries=$smoke.binaries; runtime=$smoke.runtime
            lifecycle=$lifecycle; device_checks=$desktop
            blender=(New-BlenderFixture $proof.runtime_host.os_version $extensionHash)
        },
        @{
            role='current'; scope='native-device'; target=$target; revision=$Revision
            archive_sha256=$smoke.archive_sha256; signing_mode=$smoke.signing.mode
            host=@{ os_version=$current; os_build='26C102'; architecture='arm64' }
            binaries=$smoke.binaries; runtime=$smoke.runtime; lifecycle=$lifecycle; device_checks=@{}
            blender=(New-BlenderFixture $current $extensionHash)
        }
    )
    $complete = $proof | ConvertTo-Json -Depth 24
    $signed = $complete | ConvertFrom-Json
    $dmg = $signed.package_smokes[0]
    foreach ($guest in $dmg, $dmg.current_hosted_smoke) {
        $guest.signing.mode = 'developer-id'
        $guest.signing.reason = $null
        $guest.signing.notarization = 'stapled-and-validated'
    }
    foreach ($device in $signed.macos_devices) { $device.signing_mode = 'developer-id' }
    Write-MacosFixture ($signed | ConvertTo-Json -Depth 24)
    Invoke-MacosEvidenceFixture $nativeValidation
    $dmg.current_hosted_smoke.signing.notarization = @()
    Write-MacosFixture ($signed | ConvertTo-Json -Depth 24)
    Assert-RejectedMacosEvidence $nativeValidation 'stapled notarization'

    Write-MacosFixture $complete
    Invoke-MacosEvidenceFixture $nativeValidation
    foreach ($role in 'minimum', 'current') {
        foreach ($edit in @(
            { param($guest) $guest.PSObject.Properties.Remove('verified_image_sha256') },
            { param($guest) $guest.verified_image_sha256 = @($guest.archive_sha256) },
            { param($guest) $guest.verified_image_sha256 = 'f' * 64 }
        )) {
            $changed = $complete | ConvertFrom-Json
            $guest = $changed.package_smokes[0]
            if ($role -ceq 'current') { $guest = $guest.current_hosted_smoke }
            & $edit $guest
            Write-MacosFixture ($changed | ConvertTo-Json -Depth 24)
            Assert-RejectedMacosEvidence $nativeValidation 'verified macOS disk image digest'
        }
    }
    foreach ($case in @(
        @{ edit={ param($p) $p.package_smokes[0].mount=@() }; error='DMG mount' },
        @{ edit={ param($p) $p.package_smokes[0].signing=@($p.package_smokes[0].signing) }; error='signature evidence object' },
        @{ edit={ param($p) $p.build_host=@($p.build_host) }; error='incompatible native macOS host' },
        @{ edit={ param($p) $p.macos_devices[1].blender=@($p.macos_devices[1].blender) }; error='current macOS device' },
        @{ edit={ param($p) $p.macos_devices[0].device_checks=@($p.macos_devices[0].device_checks) }; error='device checks' },
        @{ edit={ param($p) $p.package_smokes[0].current_hosted_smoke.relocation=@('success') }; error='DMG mount' },
        @{ edit={ param($p) $p.package_smokes[0].cli_symlink=@() }; error='DMG mount' },
        @{ edit={ param($p) $p.signing_sha256=@($p.signing_sha256) }; error='signing digest' },
        @{ edit={ param($p) $p.package_smokes[0].current_hosted_smoke.signing_sha256=@() }; error='signing digest' },
        @{ edit={ param($p) $p.package_smokes[0].signing.signature=@() }; error='signature evidence' },
        @{ edit={ param($p) $p.package_smokes[0].current_hosted_smoke.signing.mode=@('ad-hoc') }; error='signing mode' },
        @{ edit={ param($p) $p.package_smokes[0].current_hosted_smoke.workflow_attempt=@() }; error='different release or workflow run' },
        @{ edit={ param($p) $p.package_smokes[0].current_hosted_smoke.revision=@($p.revision) }; error='different release or workflow run' },
        @{ edit={ param($p) $p.build_host.os_build=@() }; error='incompatible native macOS host' },
        @{ edit={ param($p) $p.package_smokes[0].binaries[0].cpu_subtype=@(0) }; error='Mach-O CPU' },
        @{ edit={ param($p) $p.macos_devices[0].lifecycle.finder_install=@() }; error='finder_install' },
        @{ edit={ param($p) $p.macos_devices[0].device_checks.clipboard=@('success') }; error='clipboard' },
        @{ edit={ param($p) $p.macos_devices[1].blender.installed_import=@() }; error='current macOS device' },
        @{ edit={ param($p) $p.macos_devices[1].role=@('current') }; error='distinct minimum and current' },
        @{ edit={ param($p) $p.package_smokes[0].signing.signature='skipped' }; error='signature evidence' },
        @{ edit={ param($p) $p.package_smokes[0].signing.mode='developer-id' }; error='stapled notarization' },
        @{ edit={
            param($p)
            $p.package_smokes[0].signing.reason='package-dry-run'
            $p.package_smokes[0].current_hosted_smoke.signing.reason='package-dry-run'
        }; error='dry-run DMG' },
        @{ edit={ param($p) $p.package_smokes[0].binaries[0].sha256='f' * 64 }; error='differs from release build' },
        @{ edit={ param($p) $p.package_smokes[0].runtime.metal_adapter='skipped' }; error='metal_adapter' },
        @{ edit={ param($p) $p.package_smokes[0].PSObject.Properties.Remove('profile_roundtrip') }; error='isolated GUI profile' },
        @{ edit={ param($p) $p.package_smokes[0].current_hosted_smoke.profile_roundtrip='skipped' }; error='isolated GUI profile' },
        @{ edit={ param($p) $p.package_smokes[0].profile_roundtrip=@('success') }; error='isolated GUI profile' },
        @{ edit={ param($p) $p.package_smokes[0].PSObject.Properties.Remove('current_hosted_smoke') }; error='current macOS hosted package smoke is required' },
        @{ edit={ param($p) $p.build_host.os_version='27.2' }; error='minimum macOS package smoke requires macOS 26' },
        @{ edit={ param($p) $p.runtime_host.os_version='27.2' }; error='minimum macOS package smoke requires macOS 26' },
        @{ edit={ param($p) $p.package_smokes[0].current_hosted_smoke.runtime_host.os_version='26.2' }; error='current macOS package smoke requires macOS 27' },
        @{ edit={ param($p) $p.package_smokes[0].current_hosted_smoke.workflow_run='https://github.com/p4kx-org/p4kx/actions/runs/2' }; error='different release or workflow run' },
        @{ edit={ param($p) $p.package_smokes[0].current_hosted_smoke.revision='f' * 40 }; error='different release or workflow run' },
        @{ edit={ param($p) $p.package_smokes[0].current_hosted_smoke.archive_sha256='f' * 64 }; error='source/target/digest differs' },
        @{ edit={ param($p) $p.package_smokes[0].current_hosted_smoke.binaries[0].sha256='f' * 64 }; error='differs from release build' },
        @{ edit={ param($p) $p.package_smokes[0].current_hosted_smoke.signing_sha256='f' * 64 }; error='signing digest differs' },
        @{ edit={ param($p) $p.package_smokes[0].current_hosted_smoke.runtime.gui_frames='skipped' }; error='gui_frames' },
        @{ edit={
            param($p)
            $p.package_smokes[0].current_hosted_smoke.runtime | Add-Member -NotePropertyName metal_adapter -NotePropertyValue 'success'
        }; error='producer Metal test' },
        @{ edit={ param($p) $p.macos_devices[0].archive_sha256='f' * 64 }; error='different release bytes' },
        @{ edit={ param($p) $p.macos_devices[0].binaries[0].sha256='f' * 64 }; error='different packaged binary' },
        @{ edit={ param($p) $p.macos_devices[1].host.os_version='26.0' }; error='Incorrect macOS version' },
        @{ edit={ param($p) $p.macos_devices[0].host.architecture='x64' }; error='incompatible native macOS host' },
        @{ edit={ param($p) $p.macos_devices[1].role='minimum' }; error='distinct minimum and current' },
        @{ edit={ param($p) $p.macos_devices[0].lifecycle.finder_install='skipped' }; error='finder_install' },
        @{ edit={ param($p) $p.macos_devices[0].device_checks.clipboard='skipped' }; error='clipboard' },
        @{ edit={ param($p) $p.macos_devices[1].PSObject.Properties.Remove('blender') }; error='current macOS device needs a matching native Blender 5.2' },
        @{ edit={ param($p) $p.macos_devices[1].blender=$p.macos_devices[0].blender }; error='current macOS device needs a matching native Blender 5.2' },
        @{ edit={ param($p) $p.macos_devices[0].blender.extension_sha256='f' * 64 }; error='minimum macOS device needs a matching native Blender 5.2' },
        @{ edit={ param($p) $p.macos_devices[0].blender.blender_version='5.3.0' }; error='minimum macOS device needs a matching native Blender 5.2' },
        @{ edit={ param($p) $p.macos_devices[1].blender.extension_install='skipped' }; error='current macOS device needs a matching native Blender 5.2' }
    )) {
        $changed = $complete | ConvertFrom-Json
        & $case.edit $changed
        Write-MacosFixture ($changed | ConvertTo-Json -Depth 24)
        Assert-RejectedMacosEvidence $nativeValidation $case.error
    }
    Write-MacosFixture $complete
    'different Blender extension' | Set-Content -LiteralPath $extensionPath -Encoding utf8NoBOM
    Assert-RejectedMacosEvidence $nativeValidation 'native Blender 5.2'
    'PASS: hosted macOS package evidence and optional native device and Blender receipt validation.'
} finally {
    $original | Set-Content -LiteralPath $proofPath -Encoding utf8NoBOM
    Remove-Item -LiteralPath $devicePath, $extensionPath -ErrorAction SilentlyContinue
}
