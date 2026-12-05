# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

param([Parameter(Mandatory)][string]$Directory)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'msi-transition.ps1')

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

function Test-DescriptorDiagnostics {
    $principal = 'S-1-5-21-1000-2000-3000-4102'
    $sddl = "O:${principal}G:SYD:(A;;FA;;;SY)"
    $index = @{old=Get-P4kxMsiAclDimensions ([Security.AccessControl.RawSecurityDescriptor]::new($sddl))}
    foreach ($case in @(
        @($sddl.Replace($principal,'BA'), 'owner'),
        @($sddl.Replace('G:SY','G:BA'), 'group'),
        @($sddl.Replace('FA','FR'), 'dacl,entries'),
        @($sddl.Replace('(A;;','(A;ID;'), 'dacl,entries,inherited'),
        @($sddl.Replace('D:','D:P'), 'dacl,protected=0->1'),
        @($sddl.Replace('D:','D:AI'), 'dacl,autoInherited=0->1'),
        @($sddl.Replace('D:','D:AR'), 'dacl,inheritRequired=0->1')
    )) {
        $index.new = Get-P4kxMsiAclDimensions ([Security.AccessControl.RawSecurityDescriptor]::new($case[0]))
        $message = Format-P4kxMsiAclChange $index folder old new
        if ($message -cne "[P4KX-MSI-ACL] folder $($case[1])") { throw 'Incorrect ACL change classification.' }
        $private = "$principal`n[P4KX-MSI-ACL] folder owner $principal`n[P4KX-MSI-ACL] file[0] unknown`n"
        if ((Get-P4kxMsiAclFailureDetail "$private$message`r`n") -cne " $message") { throw 'Unsafe or missing job diagnostic.' }
    }
    $line = '[P4KX-MSI-ACL] file[0] owner'
    $bounded = Get-P4kxMsiAclFailureDetail (("$line`n") * 10)
    if ($bounded -cne ((" $line" * 8) + ' (+2 in lifecycle-worker-stderr.log)')) { throw 'Unbounded ACL error detail.' }
}

function Test-ChangedAcl([string]$Path, [string]$Kind) {
    $prior = Read-P4kxTransitionState $journal 'state/installed/check' $capture $null
    Assert-P4kxMatchingMsiInstalledState $prior $baseline
    $sddl = (Get-Acl -LiteralPath $capture.Folder).GetSecurityDescriptorSddlForm('Owner, Group, Access')
    if ($prior.folder_acl_sha256 -cne (Get-P4kxMsiSecurityDigest $sddl)) { throw 'Folder digest differs from SDDL.' }
    $acl = Get-Acl -LiteralPath $Path
    $acl.SetAccessRuleProtection(!$acl.AreAccessRulesProtected, $true)
    Set-Acl -LiteralPath $Path -AclObject $acl
    $changed = Get-P4kxMsiInstalledState @capture
    $reason = if ($Kind -eq 'file') { 'differs at acl_sha256' } else { 'permissions changed' }
    Assert-StateRejected { Assert-P4kxMatchingMsiInstalledState $changed $baseline } $reason
    $log = [IO.StringWriter]::new()
    $saved = [Console]::Error
    try {
        [Console]::SetError($log)
        Assert-StateRejected { Read-P4kxTransitionState $journal 'state/repaired/check' $capture $prior } $reason
    } finally {
        [Console]::SetError($saved)
        $log.Dispose()
    }
    $object = if ($Kind -ceq 'file') { "file[$([Array]::IndexOf($prior.files.name, 'NOTICE'))]" } else { $Kind }
    $message = Get-P4kxMsiAclFailureDetail $log.ToString()
    if (!$message.Contains("[P4KX-MSI-ACL] $object dacl") -or $message -cnotmatch 'protected=[01]->[01]' -or
        $log.ToString() -match 'S-1-|[A-Za-z]:\\|NOTICE|\.lnk') { throw "Unsafe or missing ACL diagnosis for $Kind." }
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

Test-DescriptorDiagnostics
$root = (New-Item -ItemType Directory -Path $Directory).FullName
foreach ($platform in (Get-P4kxPlatformContract).targets | Where-Object os -CEQ windows) {
    $hostRoot = (New-Item -ItemType Directory -Path (Join-Path $root $platform.target)).FullName
    $journal = New-P4kxMsiPhaseContext $hostRoot $platform.target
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
