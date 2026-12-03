$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'platform-contract.ps1')
. (Join-Path $PSScriptRoot 'native-evidence.ps1')

function Get-P4kxWindowsPortableIdentity([string]$Target, [string]$Version) {
    $platform = Get-P4kxPlatform -Target $Target
    $null = Get-P4kxAssetName -Target $Target -Version $Version -Package portable-zip
    if ($platform.os -cne 'windows' -or $env:GITHUB_REPOSITORY -cne 'p4kx-org/p4kx' -or
        $env:GITHUB_SHA -cnotmatch '\A(?:[0-9a-f]{40}|[0-9a-f]{64})\z' -or
        $env:GITHUB_RUN_ID -cnotmatch '\A[1-9][0-9]*\z' -or $env:GITHUB_RUN_ATTEMPT -cnotmatch '\A[1-9][0-9]*\z') {
        throw 'Portable evidence requires a Windows target and valid repository workflow identity.'
    }
    return @{
        role='windows-portable-proof'; repository=$env:GITHUB_REPOSITORY; revision=$env:GITHUB_SHA
        run=$env:GITHUB_RUN_ID; target=$Target; version=$Version; arch=$platform.arch; os=$platform.os; outcome='success'
    }
}

function Assert-P4kxWindowsPortableProof {
    param($Proof, [Collections.IDictionary]$Digests, [string]$Target, [string]$Version, [string]$Path)
    $expected = Get-P4kxWindowsPortableIdentity $Target $Version
    if ($Proof -isnot [Collections.IDictionary] -or $Proof.schema -isnot [long] -or $Proof.schema -ne 1 -or
        $Proof.attempt -isnot [string] -or $Proof.attempt -cnotmatch '\A[1-9][0-9]*\z' -or
        [long]$Proof.attempt -gt [long]$env:GITHUB_RUN_ATTEMPT) {
        throw 'Portable receipt schema or workflow attempt differs.'
    }
    foreach ($field in $expected.Keys) {
        if (![object]::Equals($Proof[$field], $expected[$field])) {
            throw "Portable receipt differs for $field."
        }
    }
    foreach ($field in 'os_version','image_os','image_version') {
        if ($Proof[$field] -isnot [string] -or [string]::IsNullOrWhiteSpace($Proof[$field])) {
            throw "Portable receipt lacks host metadata for $field."
        }
    }
    $targets = @((Get-P4kxPlatformContract).targets | Where-Object os -CEQ windows | ForEach-Object target)
    if ($Proof.manifests -isnot [Collections.IDictionary] -or
        $Digests.psbase.Count -ne $targets.Count -or $Proof.manifests.psbase.Count -ne $targets.Count) {
        throw 'Portable evidence requires the two Windows input manifests.'
    }
    foreach ($name in $targets) {
        if ($Digests.psbase.Keys -cnotcontains $name -or $Digests[$name] -isnot [string] -or
            $Digests[$name] -cnotmatch '\A[0-9a-f]{64}\z' -or ![object]::Equals($Proof.manifests[$name], $Digests[$name])) {
            throw "Portable input manifest differs for $name."
        }
    }
    $digest = (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
    if (![object]::Equals($Proof.runtime_sha256, $digest)) {
        throw 'The portable smoke result digest differs.'
    }
    $smoke = Get-Content -LiteralPath $Path -Raw | ConvertFrom-Json
    if (![object]::Equals($smoke.package, 'portable-zip') -or ![object]::Equals($smoke.target, $Target)) {
        throw 'The portable smoke package or target differs.'
    }
    Assert-P4kxBinaryEvidence $smoke (Get-P4kxPlatform -Target $Target)
    foreach ($check in Get-P4kxPackagedApplicationChecks) {
        if (![object]::Equals($smoke.runtime.$check, 'success')) {
            throw "Portable runtime check '$check' did not succeed."
        }
    }
}

<#
.SYNOPSIS
Returns the verified portable smoke path for a matching run and pair of package manifests.
#>
function Confirm-P4kxWindowsPortableProof {
    param(
        [Parameter(Mandatory)][string]$Directory,
        [Parameter(Mandatory)][Collections.IDictionary]$Digests,
        [Parameter(Mandatory)][string]$Target,
        [Parameter(Mandatory)][string]$Version
    )
    $proof = Get-Content -LiteralPath (Join-Path $Directory 'portable-proof.json') -Raw | ConvertFrom-Json -AsHashtable
    $path = (Resolve-Path -LiteralPath (Join-Path $Directory 'runtime.json')).ProviderPath
    Assert-P4kxWindowsPortableProof $proof $Digests $Target $Version $path
    return $path
}

<#
.SYNOPSIS
Binds a native portable smoke result to its host and package inputs in a fresh directory.
#>
function New-P4kxWindowsPortableProof {
    param(
        [Parameter(Mandatory)][string]$Directory,
        [Parameter(Mandatory)][Collections.IDictionary]$Digests,
        [Parameter(Mandatory)][string]$Target,
        [Parameter(Mandatory)][string]$Version,
        [Parameter(Mandatory)][string]$Result
    )
    $platform = Get-P4kxPlatform -Target $Target
    Assert-P4kxNativeHost $platform
    $null = New-Item -ItemType Directory -Path $Directory -ErrorAction Stop
    $path = Join-Path $Directory 'runtime.json'
    Copy-Item -LiteralPath $Result -Destination $path
    $proof = Get-P4kxWindowsPortableIdentity $Target $Version
    $proof.schema = 1L
    $proof.attempt = $env:GITHUB_RUN_ATTEMPT
    $proof.os_version = [Environment]::OSVersion.VersionString
    $proof.image_os = $env:ImageOS
    $proof.image_version = $env:ImageVersion
    $proof.manifests = $Digests
    $proof.runtime_sha256 = (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant()
    Assert-P4kxWindowsPortableProof $proof $Digests $Target $Version $path
    $proof | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath (Join-Path $Directory 'portable-proof.json') -Encoding utf8NoBOM
}
