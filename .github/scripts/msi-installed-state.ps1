# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'msi-database.ps1')
. (Join-Path $PSScriptRoot 'msi-state-evidence.ps1')
. (Join-Path $PSScriptRoot 'native-application-binaries.ps1')
. (Join-Path $PSScriptRoot 'windows-runtime.ps1')

function Get-P4kxMsiOrdinaryPath([string]$Path, [bool]$Directory) {
    if ($Path -cnotmatch '\A[A-Za-z]:[\\/]') { throw 'Expected an absolute local MSI path.' }
    $full = [IO.Path]::TrimEndingDirectorySeparator([IO.Path]::GetFullPath($Path))
    $cursor = [IO.Path]::GetPathRoot($full)
    foreach ($part in $full.Substring($cursor.Length).Split('\')) {
        $cursor = [IO.Path]::Combine($cursor, $part)
        if ([IO.File]::GetAttributes($cursor) -band [IO.FileAttributes]::ReparsePoint) {
            throw 'An MSI installation path crosses a reparse point.'
        }
    }
    if ([IO.Directory]::Exists($full) -ne $Directory) { throw 'Unexpected MSI path type.' }
    return $full
}

function Get-P4kxMsiAclDigest([IO.FileSystemInfo]$Entry) {
    # The same host supplies both observations. SIDs and local paths stay out of the receipt.
    $sections = [Security.AccessControl.AccessControlSections]'Owner, Group, Access'
    $acl = [IO.FileSystemAclExtensions]::GetAccessControl($Entry, $sections)
    $bytes = [Text.Encoding]::UTF8.GetBytes($acl.GetSecurityDescriptorSddlForm($sections))
    return [Convert]::ToHexStringLower([Security.Cryptography.SHA256]::HashData($bytes))
}

function Get-P4kxMsiShortcutState([string]$Path, [string]$Folder) {
    $file = Get-P4kxMsiOrdinaryPath $Path $false
    if ([IO.Path]::GetFileName($file) -cne 'P4KX.lnk') { throw 'Unexpected Start menu shortcut name.' }
    $shell = New-Object -ComObject WScript.Shell
    $link = $null
    try {
        $link = $shell.CreateShortcut($file)
        $target = [IO.Path]::Combine($Folder, 'p4kx-gui.exe')
        if (![string]::Equals($link.TargetPath, $target, [StringComparison]::OrdinalIgnoreCase) -or
            ![string]::Equals($link.WorkingDirectory.TrimEnd('\'), $Folder, [StringComparison]::OrdinalIgnoreCase) -or
            $link.Arguments.Length -ne 0) { throw 'Unexpected Start menu launch target, working directory or arguments.' }
    } finally {
        Close-P4kxComObject $link
        Close-P4kxComObject $shell
    }
    return [ordered]@{
        target='p4kx-gui.exe'; working_directory='.'; arguments=''
        acl_sha256=Get-P4kxMsiAclDigest ([IO.FileInfo]::new($file))
    }
}

function Get-P4kxMsiPayloadNames([string]$Folder, $Names) {
    $remaining = [Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
    $ordered = [Collections.Generic.SortedSet[string]]::new([StringComparer]::Ordinal)
    foreach ($name in $Names) {
        Assert-P4kxMsiStateFileName $name
        if (!$remaining.Add($name)) { throw 'Duplicate MSI filename.' }
        $null = $ordered.Add($name)
    }
    # Enumerating one level includes hidden and system entries without descending into junctions.
    foreach ($path in [IO.Directory]::EnumerateFileSystemEntries($Folder)) {
        $name = [IO.Path]::GetFileName($path)
        if (([IO.File]::GetAttributes($path) -band ([IO.FileAttributes]::Directory -bor [IO.FileAttributes]::ReparsePoint)) -or
            !$ordered.Contains($name) -or !$remaining.Remove($name)) {
            throw 'Unexpected entry in the flat MSI installation.'
        }
    }
    if ($remaining.Count -or !$ordered.Count) { throw 'Incomplete MSI installation.' }
    return $ordered
}

function Get-P4kxMsiPayloadFiles([string]$Folder, $Names, $Binaries) {
    $digests = @{}
    foreach ($binary in $Binaries) { $digests[$binary.name + '.exe'] = $binary.sha256 }
    foreach ($name in $Names) {
        $file = [IO.FileInfo]::new([IO.Path]::Combine($Folder, $name))
        $digest = $digests[$name] ?? (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
        [ordered]@{
            name=$name
            sha256=$digest
            acl_sha256=Get-P4kxMsiAclDigest $file
        }
    }
}

<#
.SYNOPSIS
Captures the installed payload, shortcut and same-host access descriptors between MSI operations.
.DESCRIPTION
Pass the admitted MSI metadata and matching producer binaries while the installation is quiescent.
The descriptor digests cover owner, group and DACL. This observation makes no execution claim.
#>
function Get-P4kxMsiInstalledState {
    param(
        [Parameter(Mandatory)][string]$Folder,
        [Parameter(Mandatory)][string]$Shortcut,
        [Parameter(Mandatory)]$Metadata,
        [Parameter(Mandatory)]$Platform,
        [Parameter(Mandatory)][object[]]$ExpectedBinaries
    )
    if ($Platform.os -cne 'windows') { throw 'Expected a Windows platform.' }
    $root = Get-P4kxMsiOrdinaryPath $Folder $true
    $names = @(Get-P4kxMsiPayloadNames $root $Metadata.files)
    $identity = Get-Content -LiteralPath (Join-Path $root 'p4kx-distribution.json') -Raw | ConvertFrom-Json
    if (![object]::Equals($identity.target, $Platform.target) -or ![object]::Equals($identity.package, 'msi')) {
        throw 'Wrong installed distribution identity.'
    }
    $actual = @(Get-P4kxApplicationBinaryEvidence -Directory $root -Platform $Platform)
    Assert-P4kxMatchingApplicationBinaries -Actual $actual -Expected $ExpectedBinaries -Platform $Platform
    Assert-P4kxWindowsRuntimeInventory -Directory $root -Platform $Platform
    # The runtime reader enumerates visible DLLs. Include hidden and system entries in the set check.
    $runtime = Get-Content -LiteralPath (Join-Path $root 'windows-runtime.json') -Raw | ConvertFrom-Json
    $dlls = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    foreach ($name in $names) { if ($name.EndsWith('.dll', [StringComparison]::OrdinalIgnoreCase)) { $null = $dlls.Add($name) } }
    foreach ($entry in $runtime.redistributables) {
        if (!$dlls.Remove($entry.name)) { throw 'Missing or duplicate installed runtime DLL.' }
    }
    if ($dlls.Count) { throw 'Installed DLL outside the runtime inventory.' }
    $state = [ordered]@{
        schema=1; target=$Platform.target
        folder_acl_sha256=Get-P4kxMsiAclDigest ([IO.DirectoryInfo]::new($root))
        shortcut=Get-P4kxMsiShortcutState $Shortcut $root
        files=@(Get-P4kxMsiPayloadFiles $root $names $actual)
    }
    Assert-P4kxMsiInstalledState $state
    return $state
}
