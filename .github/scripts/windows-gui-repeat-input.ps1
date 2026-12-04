# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

. (Join-Path $PSScriptRoot 'windows-package-inputs.ps1')
. (Join-Path $PSScriptRoot 'native-application-binaries.ps1')
. (Join-Path $PSScriptRoot 'windows-runtime.ps1')
. (Join-Path $PSScriptRoot 'msi-runner-image.ps1')

<#
.SYNOPSIS
Extracts only flat ordinary files from the exact portable root into a fresh directory.
#>
function Expand-P4kxGuiPayload {
    param([string]$Archive, [string]$Destination)
    $root = [IO.Path]::GetFileName($Archive) -creplace '-portable\.zip\z', '/'
    $null = New-Item -ItemType Directory -Path $Destination -ErrorAction Stop
    $zip = [IO.Compression.ZipFile]::OpenRead($Archive)
    try {
        foreach ($entry in $zip.Entries) {
            $path = $entry.FullName.Replace('\','/')
            if ($path.Equals($root)) { continue }
            if (!$path.StartsWith($root, [StringComparison]::Ordinal) -or
                $path.Substring($root.Length) -cnotmatch '\A[A-Za-z0-9_-][A-Za-z0-9_.-]*[A-Za-z0-9_-]\z') {
                throw 'Unexpected portable ZIP member.'
            }
            $file = Join-Path $Destination $path.Substring($root.Length)
            [IO.Compression.ZipFileExtensions]::ExtractToFile($entry, $file, $false)
        }
    } finally { $zip.Dispose() }
}

<#
.SYNOPSIS
Binds every launch to the admitted inventory, archive and unchanged extracted payload.
#>
function Get-P4kxGuiPayloadIdentity {
    param($Platform, [string]$Payload, [bool]$Extract)
    $target = $Platform.target
    $version = $env:VERSION
    $bundle = Join-Path $env:P4KX_WINDOWS_INPUTS "windows-build-$target"
    $manifest = Confirm-P4kxWindowsInputInventory $bundle $target $version
    $inventory = Get-Content -Raw -LiteralPath (Join-Path $bundle 'windows-package-inputs.json') | ConvertFrom-Json -AsHashtable
    $name = Get-P4kxAssetName $target $version 'portable-zip'
    $archive = Join-Path $bundle "package/$name"
    $hash = $inventory.files["package/$name"]
    $build = Get-Content -Raw -LiteralPath (Join-Path $bundle 'validation/build.json') | ConvertFrom-Json -AsHashtable
    if (![object]::Equals($build.version, $version) -or ![object]::Equals($build.target, $target) -or
        ![object]::Equals($build.revision, $env:GITHUB_SHA) -or ![object]::Equals($build.archive_sha256, $hash)) {
        throw 'The native producer, version, revision or ZIP differs.'
    }
    if ($Extract) { Expand-P4kxGuiPayload $archive $Payload }
    $files = Get-P4kxWindowsInputFiles $Payload ''
    $description = Get-Content -Raw -LiteralPath (Join-Path $Payload 'p4kx-distribution.json') | ConvertFrom-Json
    if ($description.package -cne 'portable-zip' -or $description.target -cne $target) {
        throw 'Expected the native portable distribution.'
    }
    Assert-P4kxWindowsRuntimeInventory $Payload $Platform
    $actual = @(Get-P4kxApplicationBinaryEvidence $Payload $Platform)
    Assert-P4kxMatchingApplicationBinaries $actual $build.binaries $Platform
    $bytes = [Text.Encoding]::UTF8.GetBytes(($files | ConvertTo-Json -Compress))
    return [ordered]@{
        version=$version; producer_attempt=$inventory.attempt; manifest_sha256=$manifest
        archive_sha256=$hash; gui_sha256=$files['p4kx-gui.exe']
        payload_sha256=[Convert]::ToHexStringLower([Security.Cryptography.SHA256]::HashData($bytes))
    }
}

<#
.SYNOPSIS
Maps the requested mode to child settings. A null value clears an inherited override.
#>
function Get-P4kxGuiGraphics {
    param([ValidateSet('default','dx12','visual', IgnoreCase=$false)][string]$Mode)
    return [ordered]@{
        WGPU_BACKEND = if ($Mode -cne 'default') { 'dx12' }
        WGPU_DX12_PRESENTATION_SYSTEM = if ($Mode -ceq 'visual') { 'Visual' }
    }
}

<#
.SYNOPSIS
Selects bounded public host fields for the current native workflow job.
#>
function Get-P4kxGuiHostIdentity {
    param($Platform, [string]$Mode)
    Assert-P4kxNativeHost $Platform
    $arch = [Runtime.InteropServices.RuntimeInformation]::ProcessArchitecture.ToString()
    $image = Get-P4kxMsiRunnerImage
    if ($Platform.os -cne 'windows' -or $arch -ine $Platform.runner_arch -or
        $env:GITHUB_ACTIONS -cne 'true' -or $env:RUNNER_ENVIRONMENT -cne 'github-hosted' -or
        $env:GITHUB_JOB -cnotmatch '\A[A-Za-z_][A-Za-z0-9_-]{0,99}\z' -or
        $env:VERSION.Length -gt 100 -or !$image.image_os -or !$image.image_version) {
        throw 'The GUI diagnostic requires an identified native hosted Windows job.'
    }
    return [ordered]@{
        revision=$env:GITHUB_SHA; run=$env:GITHUB_RUN_ID; attempt=$env:GITHUB_RUN_ATTEMPT
        job=$env:GITHUB_JOB; target=$Platform.target; mode=$Mode
        graphics=Get-P4kxGuiGraphics $Mode
        os_version=[Environment]::OSVersion.Version.ToString(); process_arch=$arch
        image_os=$image.image_os; image_version=$image.image_version
    }
}
