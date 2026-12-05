$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'platform-contract.ps1')
. (Join-Path $PSScriptRoot 'native-evidence.ps1')

function Get-P4kxWindowsPortableIdentity {
    param([string]$Target, [string]$Version, [string]$Revision=$env:GITHUB_SHA,
        [string]$Run=$env:GITHUB_RUN_ID, [string]$Repository=$env:GITHUB_REPOSITORY)
    $platform = Get-P4kxPlatform -Target $Target
    $null = Get-P4kxAssetName -Target $Target -Version $Version -Package portable-zip
    if ($platform.os -cne 'windows' -or $Repository -cne 'p4kx-org/p4kx' -or
        $Revision -cnotmatch '\A(?:[0-9a-f]{40}|[0-9a-f]{64})\z' -or
        $Run -cnotmatch '\A[1-9][0-9]*\z') {
        throw 'Portable evidence requires a Windows target and valid repository workflow identity.'
    }
    return [ordered]@{
        role='windows-portable-proof'; repository=$Repository; revision=$Revision
        run=$Run; target=$Target; version=$Version; arch=$platform.arch; os=$platform.os; outcome='success'
    }
}

function Get-P4kxPortableJsonDigest([string]$Json) {
    [Convert]::ToHexStringLower([Security.Cryptography.SHA256]::HashData([Text.Encoding]::UTF8.GetBytes($Json)))
}

function Read-P4kxWindowsPortableEnvelope([string]$Path) {
    $proof = Get-Content -LiteralPath $Path -Raw | ConvertFrom-Json -AsHashtable -DateKind String -NoEnumerate
    if ($proof -isnot [Collections.IDictionary]) { throw "Expected an evidence object in $Path." }
    return $proof
}

function Assert-P4kxWindowsPortableEnvelope {
    param($Proof, $Expected, $Digests, $LastAttempt)
    if ($LastAttempt -isnot [string] -or $LastAttempt -cnotmatch '\A[1-9][0-9]*\z') {
        throw 'Invalid maximum portable workflow attempt.'
    }
    if ($Proof -isnot [Collections.IDictionary] -or $Proof.schema -isnot [long] -or $Proof.schema -ne 2 -or
        $Proof.attempt -isnot [string] -or $Proof.attempt -cnotmatch '\A[1-9][0-9]*\z' -or
        [long]$Proof.attempt -gt [long]$LastAttempt) {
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
    $folder = $Proof.existing_folder
    $keys = @('target','revision','run','attempt','manifests','stages')
    if ($folder -isnot [Collections.IDictionary] -or $folder.psbase.Count -ne $keys.Count -or
        @($keys | Where-Object { $folder.psbase.Keys -cnotcontains $_ }).Count) {
        throw 'Missing or malformed existing-folder evidence.'
    }
    foreach ($key in 'target','revision','run','attempt') {
        if (![object]::Equals($Proof[$key], $folder[$key])) { throw "Existing-folder evidence differs for $key." }
    }
    $stages = @('installed-permissions','repaired-permissions','rollback-permissions','upgraded-permissions',
        'empty-folder-removed','occupied-installed','foreign-content-preserved')
    if ($folder.stages -isnot [array] -or $folder.stages.Count -ne $stages.Count) {
        throw 'Incomplete existing-folder checks.'
    }
    for ($i = 0; $i -lt $stages.Count; $i++) {
        if (![object]::Equals($folder.stages[$i], $stages[$i])) {
            throw "Missing or misordered existing-folder check '$($stages[$i])'."
        }
    }
    $targets = @((Get-P4kxPlatformContract).targets | Where-Object os -CEQ windows | ForEach-Object target)
    if ($Digests -isnot [Collections.IDictionary] -or $Proof.manifests -isnot [Collections.IDictionary] -or
        $folder.manifests -isnot [Collections.IDictionary] -or $folder.manifests.psbase.Count -ne $targets.Count -or
        $Digests.psbase.Count -ne $targets.Count -or $Proof.manifests.psbase.Count -ne $targets.Count) {
        throw 'Portable evidence requires the two Windows input manifests.'
    }
    foreach ($name in $targets) {
        if ($Proof.manifests.psbase.Keys -cnotcontains $name -or $folder.manifests.psbase.Keys -cnotcontains $name -or
            $Digests.psbase.Keys -cnotcontains $name -or $Digests[$name] -isnot [string] -or
            $Digests[$name] -cnotmatch '\A[0-9a-f]{64}\z' -or ![object]::Equals($Proof.manifests[$name], $Digests[$name]) -or
            ![object]::Equals($folder.manifests[$name], $Digests[$name])) {
            throw "Portable input manifest differs for $name."
        }
    }
    if ($Proof.runtime_sha256 -isnot [string] -or $Proof.runtime_sha256 -cnotmatch '\A[a-f0-9]{64}\z') {
        throw 'Missing portable smoke digest.'
    }
}

function Assert-P4kxWindowsPortableProof {
    param($Proof, [Collections.IDictionary]$Digests, [string]$Target, [string]$Version, [string]$Path)
    $expected = Get-P4kxWindowsPortableIdentity $Target $Version
    Assert-P4kxWindowsPortableEnvelope $Proof $expected $Digests $env:GITHUB_RUN_ATTEMPT
    $digest = (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
    if (![object]::Equals($Proof.runtime_sha256, $digest)) {
        throw 'The portable smoke result digest differs.'
    }
    $smoke = Read-P4kxEvidenceObject $Path
    if (![object]::Equals($smoke.package, 'portable-zip') -or ![object]::Equals($smoke.target, $Target)) {
        throw 'The portable smoke package or target differs.'
    }
    Assert-P4kxBinaryEvidence $smoke (Get-P4kxPlatform -Target $Target)
    if (!(Test-P4kxEvidenceObject $smoke.runtime)) { throw 'Portable runtime checks must be an object.' }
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
    $proof = Read-P4kxWindowsPortableEnvelope (Join-Path $Directory 'portable-proof.json')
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
        [Parameter(Mandatory)][Collections.IDictionary]$ExistingFolder,
        [Parameter(Mandatory)][string]$Result
    )
    $platform = Get-P4kxPlatform -Target $Target
    Assert-P4kxNativeHost $platform
    $Directory = (New-Item -ItemType Directory -Path $Directory -ErrorAction Stop).FullName
    $path = Join-Path $Directory 'runtime.json'
    Copy-Item -LiteralPath $Result -Destination $path
    $proof = Get-P4kxWindowsPortableIdentity $Target $Version
    $proof.schema = 2L
    $proof.existing_folder = $ExistingFolder
    $proof.attempt = $env:GITHUB_RUN_ATTEMPT
    $proof.os_version = [Environment]::OSVersion.VersionString
    $proof.image_os = $env:ImageOS
    $proof.image_version = $env:ImageVersion
    $proof.manifests = $Digests
    $proof.runtime_sha256 = (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant()
    Assert-P4kxWindowsPortableProof $proof $Digests $Target $Version $path
    # Compact UTF-8 without a trailing newline lets offline assembly verify the embedded receipt bytes.
    [IO.File]::WriteAllText((Join-Path $Directory 'portable-proof.json'), ($proof | ConvertTo-Json -Depth 6 -Compress))
}
