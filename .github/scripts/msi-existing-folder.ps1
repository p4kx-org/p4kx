# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'msi-installed-state.ps1')
. (Join-Path $PSScriptRoot 'msi-installation.ps1')

function New-P4kxExistingMsiFolder([string]$Folder, [hashtable]$Index) {
    $null = New-Item -ItemType Directory -Path $Folder
    $entry = [IO.DirectoryInfo]::new((Get-P4kxMsiOrdinaryPath $Folder $true))
    $user = [Security.Principal.WindowsIdentity]::GetCurrent()
    try {
        $sections = [Security.AccessControl.AccessControlSections]'Owner, Access'
        $sid = [Security.Principal.SecurityIdentifier]
        $acl = [IO.FileSystemAclExtensions]::GetAccessControl($entry, $sections)
        if (!$user.User.Equals($acl.GetOwner($sid))) { $acl.SetOwner($user.User) }
        $rule = [Security.AccessControl.FileSystemAccessRule]::new($user.User, 'ReadAttributes', 'Allow')
        $acl.AddAccessRule($rule)
        [IO.FileSystemAclExtensions]::SetAccessControl($entry, $acl)
        $actual = [IO.FileSystemAclExtensions]::GetAccessControl($entry, $sections)
        $explicit = @($actual.GetAccessRules($true, $false, $sid) | Where-Object {
            $_.IdentityReference.Equals($user.User) -and $_.AccessControlType -eq $rule.AccessControlType -and
            $_.InheritanceFlags -eq $rule.InheritanceFlags -and $_.FileSystemRights -eq $rule.FileSystemRights
        })
        if (!$user.User.Equals($actual.GetOwner($sid)) -or $actual.AreAccessRulesProtected -or
            !$actual.GetAccessRules($false, $true, $sid).Count -or $explicit.Count -ne 1) {
            throw 'Cannot establish the test folder owner and explicit and inherited permissions.'
        }
    } finally { $user.Dispose() }
    return Get-P4kxMsiAclDigest $entry $Index
}

function Assert-P4kxExistingMsiFolder([string]$Folder, [hashtable]$Index, [string]$Expected, [string]$Report) {
    $entry = [IO.DirectoryInfo]::new((Get-P4kxMsiOrdinaryPath $Folder $true))
    $actual = Get-P4kxMsiAclDigest $entry $Index
    if ($actual -cne $Expected) {
        Write-P4kxFolderResult $Report (Format-P4kxMsiAclChange $Index folder $Expected $actual)
        throw 'The existing folder security descriptor changed.'
    }
}

function New-P4kxForeignMsiFile([string]$Directory) {
    $root = Get-P4kxMsiOrdinaryPath $Directory $true
    $path = Join-Path $root "$([guid]::NewGuid()).txt"
    $stream = [IO.File]::Open($path, [IO.FileMode]::CreateNew)
    try { $stream.Write([guid]::NewGuid().ToByteArray()) }
    finally { $stream.Dispose() }
    return @{path=$path; hash=(Get-FileHash -LiteralPath $path).Hash}
}

function Assert-P4kxForeignMsiFile($Marker, [switch]$OnlyEntry) {
    $path = Get-P4kxMsiOrdinaryPath $Marker.path $false
    if ((Get-FileHash -LiteralPath $path).Hash -cne $Marker.hash) { throw 'Foreign content changed.' }
    if ($OnlyEntry) {
        $null = Get-P4kxMsiPayloadNames (Split-Path $path) @([IO.Path]::GetFileName($path))
    }
}

function Write-P4kxFolderResult([string]$Report, [string]$Message) {
    Add-Content -LiteralPath $Report -Value $Message
    Write-Host $Message
}

function Invoke-P4kxFolderMsi([hashtable]$Run, [string]$Name, [string[]]$Arguments, [int]$Expected = 0) {
    Write-P4kxFolderResult $Run.report "MSI existing profile $Name started"
    $log = Join-Path $Run.directory "$Name.log"
    # Native logs and PATH snapshots stay private on the disposable host.
    try { Invoke-P4kxMsiexec -Arguments $Arguments -Log $log -ExpectedCode $Expected *> $null }
    catch {
        if ($_.Exception.Message -cmatch '\AMSI exited (-?[0-9]+), expected ') {
            Write-P4kxFolderResult $Run.report "MSI existing profile $Name exited $($Matches[1]), expected $Expected"
        }
        throw
    }
    Write-P4kxFolderResult $Run.report "MSI existing profile $Name exited $Expected"
}

<#
.SYNOPSIS
Emits each completed native check in order for the portable receipt.
#>
function Invoke-P4kxExistingFolderChecks($Msi, $Current, $NextMsi, $Next, $Folder, $Shortcut, $Directory, $Report) {
    $run = @{directory=$Directory; report=$Report}
    $original = Get-P4kxUserPathState
    Assert-P4kxUninstalled $Current.upgrade $Folder $Shortcut $original
    $parent = Split-Path $Folder
    $null = [IO.Directory]::CreateDirectory($parent)
    $sibling = New-P4kxForeignMsiFile $parent
    # A file inside the installation would prevent deletion and hide a rollback owner change.
    $index = @{}
    $descriptor = New-P4kxExistingMsiFolder $Folder $index
    $probe = Join-Path $Directory 'rollback.msi'
    New-P4kxRollbackMsi $NextMsi $probe
    Invoke-P4kxFolderMsi $run install @('/i',$Msi)
    Assert-P4kxInstalledProduct $Current $Folder $Shortcut
    Assert-P4kxExistingMsiFolder $Folder $index $descriptor $Report
    'installed-permissions'
    Invoke-P4kxFolderMsi $run repair @('/fa',$Current.product)
    Assert-P4kxExistingMsiFolder $Folder $index $descriptor $Report
    'repaired-permissions'
    Invoke-P4kxFolderMsi $run rollback @('/i',$probe) 1603
    Assert-P4kxPostExecuteRollback (Join-Path $Directory 'rollback.log')
    Assert-P4kxInstalledProduct $Current $Folder $Shortcut
    Assert-P4kxExistingMsiFolder $Folder $index $descriptor $Report
    'rollback-permissions'
    Invoke-P4kxFolderMsi $run upgrade @('/i',$NextMsi)
    Assert-P4kxInstalledProduct $Next $Folder $Shortcut
    Assert-P4kxExistingMsiFolder $Folder $index $descriptor $Report
    'upgraded-permissions'
    Invoke-P4kxFolderMsi $run uninstall @('/x',$Next.product)
    Assert-P4kxUninstalled $Current.upgrade $Folder $Shortcut $original
    Assert-P4kxForeignMsiFile $sibling
    'empty-folder-removed'
    Write-P4kxFolderResult $Report 'PASS: existing folder permissions survived rollback and the empty folder was removed.'

    $null = New-Item -ItemType Directory -Path $Folder
    $foreign = New-P4kxForeignMsiFile $Folder
    Invoke-P4kxFolderMsi $run occupied-install @('/i',$Msi)
    Assert-P4kxInstalledProduct $Current $Folder $Shortcut
    'occupied-installed'
    Invoke-P4kxFolderMsi $run occupied-uninstall @('/x',$Current.product)
    Assert-P4kxMsiRegistrationAbsent $Current.upgrade $Shortcut
    Assert-P4kxPathRestored $original (Get-P4kxUserPathState)
    Assert-P4kxForeignMsiFile $sibling
    Assert-P4kxForeignMsiFile $foreign -OnlyEntry
    'foreign-content-preserved'
    Write-P4kxFolderResult $Report 'PASS: uninstall preserved foreign content and removed all installed files.'
}
