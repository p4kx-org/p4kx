# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'platform-contract.ps1')

<#
.SYNOPSIS
Hashes all ordinary files except the inventory being written or checked.
#>
function Get-P4kxWindowsInputFiles {
    param([string]$Directory, [string]$ManifestName)
    $root = Get-Item -LiteralPath $Directory -Force
    if (!$root.PSIsContainer -or ($root.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw 'Native input root must be an ordinary directory.'
    }
    $files = [Collections.Generic.SortedDictionary[string,string]]::new([StringComparer]::Ordinal)
    foreach ($entry in Get-ChildItem -LiteralPath $root.FullName -Force -Recurse) {
        if ($entry.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'Native input contains a link.' }
        if ($entry.PSIsContainer) { continue }
        $relative = [IO.Path]::GetRelativePath($root.FullName, $entry.FullName).Replace('\', '/')
        if ($relative -ceq $ManifestName) { continue }
        $files.Add($relative, (Get-FileHash -LiteralPath $entry.FullName -Algorithm SHA256).Hash.ToLowerInvariant())
    }
    return ,$files
}

<#
.SYNOPSIS
Requires the native lifecycle inputs for the selected Windows CPU.
#>
function Assert-P4kxWindowsInputFiles {
    param($Files, [string]$Target, [string]$Version)
    $platform = Get-P4kxPlatform -Target $Target
    if ($platform.os -cne 'windows') { throw 'Expected a native Windows target.' }
    $required = @('validation/build.json', 'validation/next.msi', 'validation/adapter.json', 'validation/package-tools.json',
        'fixture/hello.txt', 'fixture/native-smoke.p4k', 'comparison/p4kx-msi-registry-fixture.exe',
        'msi-helper/payload/p4kx-msi-path.exe', 'msi-helper/payload/p4kx-msi-helper.json',
        'msi-helper/payload/p4kx-msi-helper.cdx.json', 'msi-helper/payload/p4kx-msi-helper-NOTICE.txt')
    $prefix = Get-P4kxAssetPrefix $platform $Version
    foreach ($app in 'p4kx', 'p4kx-gui', 'p4kx-mcp') {
        $required += "package/$prefix-$app.cdx.json"
    }
    foreach ($kind in 'msi', 'portable-zip') {
        $required += 'package/' + (Get-P4kxAssetName -Target $Target -Version $Version -Package $kind)
    }
    $legacy = 'comparison/P4K-Extractor-0.2.0-x86_64.msi'
    if ($platform.arch -ceq 'amd64') { $required += $legacy }
    elseif ($Files.ContainsKey($legacy)) { throw 'ARM64 has no AMD64 predecessor.' }
    foreach ($path in $required) {
        if (!$Files.ContainsKey($path)) { throw "Required native package input is missing: $path" }
    }
}

<#
.SYNOPSIS
Selects the inventory and binds its identity independently of the downloaded JSON.
#>
function Get-P4kxWindowsInputIdentity {
    param([string]$Target, [string]$Version, [string]$Run, [string]$ComparisonSource)
    if ($Run -cnotmatch '^[1-9][0-9]{0,17}\z' -or $env:GITHUB_SHA -cnotmatch '^(?:[0-9a-f]{40}|[0-9a-f]{64})\z') {
        throw 'Invalid native package run or revision.'
    }
    $identity = [ordered]@{target=$Target; revision=$env:GITHUB_SHA; run=$Run; version=$Version}
    if ($ComparisonSource) {
        if ($ComparisonSource -cnotmatch '^[1-9][0-9]{0,17}\z') { throw 'Invalid comparison producer.' }
        $identity.role = 'native-msi-comparison-inputs'
        $identity.producer_run = $ComparisonSource
        return @{name='msi-comparison-inputs.json'; identity=$identity}
    }
    $identity.role = 'native-windows-package-inputs'
    return @{name='windows-package-inputs.json'; identity=$identity}
}

<#
.SYNOPSIS
Seals a complete native package or a manual comparison of the same bytes.
#>
function Write-P4kxWindowsInputInventory {
    param([string]$Directory, [string]$Target, [string]$Version, [string]$ComparisonSource)
    $spec = Get-P4kxWindowsInputIdentity $Target $Version $env:GITHUB_RUN_ID $ComparisonSource
    $record = $spec.identity
    $record.schema = 1
    $record.attempt = $env:GITHUB_RUN_ATTEMPT
    if ($record.attempt -cnotmatch '^[1-9][0-9]{0,8}\z') { throw 'Invalid native package attempt.' }
    $record.files = Get-P4kxWindowsInputFiles $Directory $spec.name
    Assert-P4kxWindowsInputFiles $record.files $Target $Version
    $record | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath (Join-Path $Directory $spec.name) -Encoding utf8NoBOM
}

<#
.SYNOPSIS
Verifies a native bundle and binds its producer binaries to the portable archive and revision.
#>
function Read-P4kxWindowsProducer {
    param([string]$Bundle, [string]$Target, [string]$Version, [string]$ComparisonSource)
    $manifest = Confirm-P4kxWindowsInputInventory $Bundle $Target $Version $ComparisonSource
    $spec = Get-P4kxWindowsInputIdentity $Target $Version $env:GITHUB_RUN_ID $ComparisonSource
    $inventory = Get-Content -Raw -LiteralPath (Join-Path $Bundle $spec.name) | ConvertFrom-Json -AsHashtable
    $name = Get-P4kxAssetName $Target $Version 'portable-zip'
    $hash = $inventory.files["package/$name"]
    $build = Get-Content -Raw -LiteralPath (Join-Path $Bundle 'validation/build.json') | ConvertFrom-Json -AsHashtable
    if (![object]::Equals($build.version, $Version) -or ![object]::Equals($build.target, $Target) -or
        ![object]::Equals($build.revision, $env:GITHUB_SHA) -or ![object]::Equals($build.archive_sha256, $hash)) {
        throw 'The native producer, version, revision or ZIP differs.'
    }
    return @{
        manifest=$manifest; attempt=$inventory.attempt; archive=(Join-Path $Bundle "package/$name")
        archive_sha256=$hash; binaries=$build.binaries
    }
}

<#
.SYNOPSIS
Verifies the exact inventory, allowing a successful producer from an earlier attempt of the same run.
#>
function Confirm-P4kxWindowsInputInventory {
    param([string]$Directory, [string]$Target, [string]$Version, [string]$ComparisonSource,
        [string]$Run=$env:GITHUB_RUN_ID, [string]$LatestAttempt=$env:GITHUB_RUN_ATTEMPT)
    $spec = Get-P4kxWindowsInputIdentity $Target $Version $Run $ComparisonSource
    $path = Join-Path $Directory $spec.name
    $files = Get-P4kxWindowsInputFiles $Directory $spec.name
    Assert-P4kxWindowsInputFiles $files $Target $Version
    $record = Get-Content -LiteralPath $path -Raw | ConvertFrom-Json -AsHashtable
    if ($record -isnot [Collections.IDictionary] -or ![object]::Equals($record.schema, [long]1) -or
        $record.attempt -isnot [string] -or $record.attempt -cnotmatch '^[1-9][0-9]{0,8}\z' -or
        $LatestAttempt -cnotmatch '^[1-9][0-9]{0,8}\z' -or [long]$record.attempt -gt [long]$LatestAttempt -or
        $record.files -isnot [Collections.IDictionary] -or $record.files.psbase.Count -ne $files.Count) {
        throw 'Invalid native package inventory, attempt or file set.'
    }
    foreach ($field in $spec.identity.Keys) {
        if (![object]::Equals($record[$field], $spec.identity[$field])) { throw "Native package identity differs for $field." }
    }
    foreach ($entry in $files.GetEnumerator()) {
        if (![object]::Equals($record.files[$entry.Key], $entry.Value)) { throw ('Native package digest differs for ' + $entry.Key) }
    }
    return (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant()
}

<#
.SYNOPSIS
Admits exactly one sealed bundle per Windows target before either CPU executes package code.
#>
function Confirm-P4kxWindowsPackageInputs {
    param([string]$Directory, [string]$Version)
    $targets = @((Get-P4kxPlatformContract).targets | Where-Object os -CEQ 'windows' | Select-Object -ExpandProperty target)
    $entries = @(Get-ChildItem -LiteralPath $Directory -Force)
    if ($entries.Count -ne $targets.Count) { throw 'Expected exactly one bundle per native Windows target.' }
    $digests = [ordered]@{}
    foreach ($target in $targets) {
        $bundle = Join-Path $Directory "windows-build-$target"
        $digests[$target] = Confirm-P4kxWindowsInputInventory -Directory $bundle -Target $target -Version $Version
    }
    return $digests
}

<#
.SYNOPSIS
Adds the helper payload and seals the bundle built directly in the native input directory.
#>
function New-P4kxWindowsPackageBundle {
    param([string]$Task, [string]$Target, [string]$Version)
    $bundle = Join-Path $Task 'native-inputs'
    $helper = New-Item -ItemType Directory -Path (Join-Path $bundle 'msi-helper')
    Copy-Item -LiteralPath (Join-Path $Task 'msi-helper/payload') -Destination $helper.FullName -Recurse
    Write-P4kxWindowsInputInventory -Directory $bundle -Target $Target -Version $Version
}
