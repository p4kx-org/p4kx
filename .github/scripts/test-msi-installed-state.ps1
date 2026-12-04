# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

param([Parameter(Mandatory)][string]$Directory)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'msi-installed-state.ps1')

function Assert-StateRejected([scriptblock]$Action, [string]$Reason) {
    try { $null = & $Action } catch {
        if ($_.Exception.Message -notlike "*$Reason*") { throw }
        return
    }
    throw "Invalid MSI state accepted: $Reason"
}

function Write-TestShortcut([string]$Path, [string]$Target, [string]$WorkingDirectory, [string]$Arguments = '') {
    $shell = New-Object -ComObject WScript.Shell
    $link = $null
    try {
        $link = $shell.CreateShortcut($Path)
        $link.TargetPath = $Target
        $link.WorkingDirectory = $WorkingDirectory
        $link.Arguments = $Arguments
        $link.Save()
    } finally {
        Close-P4kxComObject $link
        Close-P4kxComObject $shell
    }
}

function New-TestInstallation($Platform, [string]$Folder) {
    $null = New-Item -ItemType Directory -Path $Folder
    $bytes = [byte[]]::new(256)
    $bytes[0] = 0x4d; $bytes[1] = 0x5a; $bytes[60] = 128
    $bytes[128] = 0x50; $bytes[129] = 0x45
    [BitConverter]::GetBytes([uint16]$Platform.pe_machine).CopyTo($bytes, 132)
    foreach ($name in 'p4kx.exe','p4kx-gui.exe','p4kx-mcp.exe','vcruntime140.dll') {
        [IO.File]::WriteAllBytes((Join-Path $Folder $name), $bytes)
    }
    @{target=$Platform.target;package='msi'} | ConvertTo-Json | Set-Content -LiteralPath "$Folder/p4kx-distribution.json"
    $dll = @{
        name='vcruntime140.dll'; machine=$Platform.pe_machine; source='Visual Studio/VC/Redist/MSVC/synthetic'
        sha256=(Get-FileHash -LiteralPath "$Folder/vcruntime140.dll").Hash.ToLowerInvariant()
    }
    @{target=$Platform.target;redistributables=@($dll)} | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath "$Folder/windows-runtime.json"
    'synthetic' | Set-Content -LiteralPath "$Folder/MICROSOFT-REDISTRIBUTABLE-NOTICE.txt"
    [IO.File]::WriteAllText("$Folder/NOTICE", 'synthetic')
    [IO.File]::SetAttributes("$Folder/NOTICE", [IO.FileAttributes]::Hidden)
}

function Test-ChangedAcl([string]$Path, [string]$Kind) {
    $acl = Get-Acl -LiteralPath $Path
    $acl.SetAccessRuleProtection(!$acl.AreAccessRulesProtected, $true)
    Set-Acl -LiteralPath $Path -AclObject $acl
    $changed = Get-P4kxMsiInstalledState @capture
    $reason = if ($Kind -eq 'file') { 'differs at acl_sha256' } else { 'permissions changed' }
    Assert-StateRejected { Assert-P4kxMatchingMsiInstalledState $changed $baseline } $reason
    switch ($Kind) {
        folder { $before = $baseline.folder_acl_sha256; $after = $changed.folder_acl_sha256 }
        shortcut { $before = $baseline.shortcut.acl_sha256; $after = $changed.shortcut.acl_sha256 }
        file {
            $before = ($baseline.files | Where-Object name -CEQ 'NOTICE').acl_sha256
            $after = ($changed.files | Where-Object name -CEQ 'NOTICE').acl_sha256
        }
    }
    if ($before -ceq $after) { throw "Missing ACL observation for $Kind." }
    return $changed
}

$root = (New-Item -ItemType Directory -Path $Directory).FullName
foreach ($platform in (Get-P4kxPlatformContract).targets | Where-Object os -CEQ windows) {
    $hostRoot = (New-Item -ItemType Directory -Path (Join-Path $root $platform.target)).FullName
    $folder = Join-Path $hostRoot 'Programs with spaces/P4KX'
    $shortcut = Join-Path $hostRoot 'P4KX.lnk'
    $gui = Join-Path $folder 'p4kx-gui.exe'
    # Shell link creation inspects existing executables. These synthetic files contain PE headers only.
    Write-TestShortcut $shortcut $gui ($folder + '\')
    $invalidLinks = @(foreach ($part in @(
        @{Target="$folder/p4kx.exe";WorkingDirectory=$folder},
        @{Target=$gui;WorkingDirectory=$hostRoot},
        @{Target=$gui;WorkingDirectory=$folder;Arguments='unexpected'}
    )) {
        $dir = New-Item -ItemType Directory -Path (Join-Path $hostRoot ([guid]::NewGuid().ToString('N')))
        $path = Join-Path $dir.FullName 'P4KX.lnk'
        Write-TestShortcut -Path $path @part
        $path
    })
    New-TestInstallation $platform $folder
    $names = @(Get-ChildItem -LiteralPath $folder -Force | Sort-Object Name -Descending | ForEach-Object Name)
    $capture = @{
        Folder=$folder; Shortcut=$shortcut; Metadata=@{files=$names}; Platform=$platform
        ExpectedBinaries=@(Get-P4kxApplicationBinaryEvidence -Directory $folder -Platform $platform)
    }
    $baseline = Get-P4kxMsiInstalledState @capture
    $wire = $baseline | ConvertTo-Json -Depth 6
    if ($baseline.files.Count -ne $names.Count -or 'NOTICE' -cnotin $baseline.files.name -or $wire -match 'S-1-|[A-Za-z]:\\') {
        throw 'Unexpected installed file coverage or leaked host identity.'
    }
    Assert-P4kxMatchingMsiInstalledState ($wire | ConvertFrom-Json) ($wire | ConvertFrom-Json -AsHashtable)
    $invalid = $wire | ConvertFrom-Json
    $invalid.files[0].sha256 = 'unknown'
    Assert-StateRejected { Assert-P4kxMatchingMsiInstalledState $invalid $invalid } 'state digest'
    $capture.Metadata.files = $names + 'notice'
    Assert-StateRejected { Get-P4kxMsiInstalledState @capture } 'Duplicate MSI filename'
    $capture.Metadata.files = $names + '../missing'
    Assert-StateRejected { Get-P4kxMsiInstalledState @capture } 'Invalid flat MSI filename'
    $capture.Metadata.files = $names + 'missing'
    Assert-StateRejected { Get-P4kxMsiInstalledState @capture } 'Incomplete MSI installation'
    $capture.Metadata.files = @($names | Where-Object { $_ -cne 'NOTICE' })
    Assert-StateRejected { Get-P4kxMsiInstalledState @capture } 'Unexpected entry'
    $capture.Metadata.files = $names
    foreach ($path in $invalidLinks) {
        $capture.Shortcut = $path
        Assert-StateRejected { Get-P4kxMsiInstalledState @capture } 'Unexpected Start menu launch'
    }
    $capture.Shortcut = $shortcut
    Assert-P4kxMatchingMsiInstalledState (Get-P4kxMsiInstalledState @capture) $baseline
    [IO.File]::AppendAllText("$folder/NOTICE", 'changed')
    Assert-StateRejected { Assert-P4kxMatchingMsiInstalledState (Get-P4kxMsiInstalledState @capture) $baseline } 'differs at sha256'
    $baseline = Get-P4kxMsiInstalledState @capture
    $baseline = Test-ChangedAcl "$folder/NOTICE" file
    $baseline = Test-ChangedAcl $shortcut shortcut
    $baseline = Test-ChangedAcl $folder folder

    $alias = Join-Path $hostRoot 'alias'
    $null = New-Item -ItemType Junction -Path $alias -Target (Split-Path $folder)
    try {
        $capture.Folder = Join-Path $alias 'P4KX'
        Assert-StateRejected { Get-P4kxMsiInstalledState @capture } 'reparse point'
    } finally {
        $capture.Folder = $folder
        [IO.Directory]::Delete($alias)
    }
    $nested = Join-Path $folder 'junction'
    $null = New-Item -ItemType Junction -Path $nested -Target $hostRoot
    try {
        Assert-StateRejected { Get-P4kxMsiInstalledState @capture } 'Unexpected entry'
    } finally {
        [IO.Directory]::Delete($nested)
    }
    [IO.File]::AppendAllText($gui, 'tampered')
    Assert-StateRejected { Get-P4kxMsiInstalledState @capture } "differs from its producer"
    [IO.File]::Copy("$folder/p4kx.exe", $gui, $true)
    [IO.File]::Copy("$folder/vcruntime140.dll", "$folder/extra.dll")
    [IO.File]::SetAttributes("$folder/extra.dll", [IO.FileAttributes]::Hidden)
    $capture.Metadata.files = $names + 'extra.dll'
    Assert-StateRejected { Get-P4kxMsiInstalledState @capture } 'outside the runtime inventory'
}
'PASS: both synthetic Windows payloads, exact MSI names, hidden files, producer bytes, ACLs, shortcut and junction rejection. No installation or application execution.'
