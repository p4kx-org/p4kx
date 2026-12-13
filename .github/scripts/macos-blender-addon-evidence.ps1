# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

. (Join-Path $PSScriptRoot 'platform-contract.ps1')
. (Join-Path $PSScriptRoot 'evidence-scalars.ps1')
. (Join-Path $PSScriptRoot 'pinned-download.ps1')
. (Join-Path $PSScriptRoot 'macos-dmg-mount.ps1')
. (Join-Path $PSScriptRoot 'macos-host-evidence.ps1')
. (Join-Path $PSScriptRoot 'macos-release-evidence.ps1')

function Get-P4kxMacosBlenderPin {
    $version = '5.2.4'
    @{
        version = $version
        url = "https://download.blender.org/release/Blender5.2/blender-$version-macos-arm64.dmg"
        sha256 = 'e73d564f97061b2496ccc5a0bd738937d2d3d0acae23621a00bbc7534dfd135f'
    }
}

function Assert-P4kxMacosBlenderAddonEvidence {
    param($Runtime, [ValidateSet('minimum', 'current')][string]$Role, [string]$AddonArtifactId, [string]$AddonHash)

    $platform = Get-P4kxPlatform -Target 'aarch64-apple-darwin'
    Assert-P4kxMacosHostedRole $Runtime.runtime_host $platform $Role
    $pin = Get-P4kxMacosBlenderPin
    $evidence = $Runtime.blender
    $failure = "The $Role macOS smoke lacks matching native Blender 5.2 LTS acceptance for the exact add-on ZIP."
    if (!(Test-P4kxEvidenceObject $Runtime) -or !(Test-P4kxEvidenceObject $evidence) -or
        $AddonArtifactId -cnotmatch '\A[1-9][0-9]*\z' -or !(Test-P4kxEvidenceSha256 $AddonHash) -or
        $Runtime.workflow_attempt -isnot [string] -or $Runtime.workflow_attempt -cnotmatch '\A[1-9][0-9]*\z' -or
        !(Test-P4kxEvidenceSha256 $evidence.blender_sha256)) {
        throw $failure
    }
    $expected = @{
        scope = 'native-blender-synthetic'
        role = $Role
        revision = $Runtime.revision
        workflow_run = $Runtime.workflow_run
        workflow_attempt = $Runtime.workflow_attempt
        extension_artifact_id = $AddonArtifactId
        extension_sha256 = $AddonHash
        cpu = 'arm64'
        os_version = $Runtime.runtime_host.os_version
        os_build = $Runtime.runtime_host.os_build
        blender_version = $pin.version
        blender_distribution_sha256 = $pin.sha256
        extension_install = 'success'
        installed_import = 'success'
    }
    foreach ($entry in $expected.GetEnumerator()) {
        $value = $evidence.($entry.Key)
        if ($value -isnot [string] -or !$value -or ![object]::Equals($value, $entry.Value)) { throw $failure }
    }
}

function Read-P4kxMacosBlenderPackageRuntime {
    param([string]$Path, [string]$Version)

    $runtime = ConvertFrom-P4kxEvidenceJson (Get-Content -LiteralPath $Path -Raw) -AsHashtable -PreserveDates
    $run = "$env:GITHUB_SERVER_URL/$env:GITHUB_REPOSITORY/actions/runs/$env:GITHUB_RUN_ID"
    if (!(Test-P4kxEvidenceObject $runtime) -or ![object]::Equals($runtime.scope, 'native-synthetic') -or
        ![object]::Equals($runtime.revision, $env:GITHUB_SHA) -or ![object]::Equals($runtime.version, $Version) -or
        ![object]::Equals($runtime.workflow_run, $run)) {
        throw 'The macOS Blender check requires the matching native package receipt.'
    }
    return $runtime
}

function Invoke-P4kxMacosBlenderAddon {
    param(
        [string]$RuntimePath,
        [ValidateSet('minimum', 'current')][string]$Role,
        [string]$Version,
        [string]$AddonDirectory,
        [ValidatePattern('\A[1-9][0-9]*\z')][string]$AddonArtifactId,
        [string]$TaskDirectory
    )

    $platform = Get-P4kxPlatform -Target 'aarch64-apple-darwin'
    $actualHost = Get-P4kxMacosHostEvidence -Platform $platform
    $runtime = Read-P4kxMacosBlenderPackageRuntime $RuntimePath $Version
    if (![object]::Equals($actualHost.os_version, $runtime.runtime_host.os_version) -or
        ![object]::Equals($actualHost.os_build, $runtime.runtime_host.os_build) -or
        ![object]::Equals($runtime.workflow_attempt, $env:GITHUB_RUN_ATTEMPT)) {
        throw 'The Blender check must run on the same native host and attempt as the DMG smoke.'
    }

    $extension = Get-P4kxReleaseBlenderExtension $AddonDirectory $Version
    $extensionHash = (Get-FileHash -LiteralPath $extension -Algorithm SHA256).Hash.ToLowerInvariant()
    $pin = Get-P4kxMacosBlenderPin
    $task = New-Item -ItemType Directory -Path $TaskDirectory
    $dmg = Join-Path $task.FullName 'blender.dmg'
    Save-P4kxPinnedDownload $pin.url $pin.sha256 $dmg
    $bundle = Copy-P4kxMacMountedBundle -Dmg $dmg -TaskDirectory $task.FullName -BundleName 'Blender.app'
    Invoke-P4kxMacTool /usr/bin/codesign @('--verify', '--deep', '--strict', $bundle) | Out-Host
    $blender = Get-Item -LiteralPath (Join-Path $bundle 'Contents/MacOS/Blender')
    if ($blender -isnot [IO.FileInfo] -or $blender.LinkType) {
        throw 'Expected the pinned Blender bundle executable.'
    }
    $architectures = @(Invoke-P4kxMacTool /usr/bin/lipo @('-archs', $blender.FullName))
    if ($architectures.Count -ne 1 -or $architectures[0] -cne 'arm64') {
        throw 'The pinned Blender bundle is not native ARM64.'
    }
    $script = Join-Path $PSScriptRoot '../../blender_addon/tests/native_extension_smoke.py'
    $smoke = Join-Path $task.FullName 'smoke'
    & python3 $script --blender $blender.FullName --zip $extension --work-root $smoke --revision $env:GITHUB_SHA
    if ($LASTEXITCODE -ne 0) { throw 'Native Blender extension acceptance failed.' }

    $receipt = ConvertFrom-P4kxEvidenceJson (Get-Content -LiteralPath (Join-Path $smoke 'result.json') -Raw) -AsHashtable -PreserveDates
    if (!(Test-P4kxEvidenceObject $receipt)) { throw 'Expected one native Blender result object.' }
    $receipt.role = $Role
    $receipt.os_build = $actualHost.os_build
    $receipt.workflow_run = $runtime.workflow_run
    $receipt.workflow_attempt = $runtime.workflow_attempt
    $receipt.extension_artifact_id = $AddonArtifactId
    $receipt.blender_distribution_sha256 = $pin.sha256
    $runtime.blender = $receipt
    Assert-P4kxMacosBlenderAddonEvidence $runtime $Role $AddonArtifactId $extensionHash
    $runtime | ConvertTo-Json -Depth 32 | Set-Content -LiteralPath $RuntimePath -Encoding utf8NoBOM
    Write-Output "Verified the exact add-on ZIP in native Blender $($pin.version) on macOS $($actualHost.os_version)."
}

function Assert-P4kxMacosBlenderAddonSet {
    param([string]$EvidenceDirectory, [string]$AddonDirectory, [string]$Version, [string]$AddonArtifactId)

    $extension = Get-P4kxReleaseBlenderExtension $AddonDirectory $Version
    $hash = (Get-FileHash -LiteralPath $extension -Algorithm SHA256).Hash.ToLowerInvariant()
    foreach ($role in @('minimum', 'current')) {
        $runtime = Read-P4kxMacosBlenderPackageRuntime (Join-Path $EvidenceDirectory "$role/$role.json") $Version
        Assert-P4kxMacosBlenderAddonEvidence $runtime $role $AddonArtifactId $hash
    }
}
