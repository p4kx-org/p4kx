# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

function Get-P4kxMsiSecurityDigest([string]$Value) {
    [Convert]::ToHexStringLower([Security.Cryptography.SHA256]::HashData([Text.Encoding]::UTF8.GetBytes($Value)))
}

<#
.SYNOPSIS
Indexes descriptor dimensions in worker memory without publishing principals or security descriptors.
#>
function Get-P4kxMsiAclDigest([IO.FileSystemInfo]$Entry, [hashtable]$Index) {
    $sections = [Security.AccessControl.AccessControlSections]'Owner, Group, Access'
    $acl = [IO.FileSystemAclExtensions]::GetAccessControl($Entry, $sections)
    $sddl = $acl.GetSecurityDescriptorSddlForm($sections)
    $digest = Get-P4kxMsiSecurityDigest $sddl
    if ($null -ne $Index -and !$Index.ContainsKey($digest)) {
        $descriptor = [Security.AccessControl.RawSecurityDescriptor]::new($acl.GetSecurityDescriptorBinaryForm(), 0)
        $Index[$digest] = Get-P4kxMsiAclDimensions $descriptor
    }
    return $digest
}

function Get-P4kxMsiAclDimensions([Security.AccessControl.RawSecurityDescriptor]$Descriptor) {
    $entries = [Collections.Generic.List[string]]::new()
    $inherited = [Collections.Generic.List[string]]::new()
    foreach ($ace in $Descriptor.DiscretionaryAcl) {
        $bytes = [byte[]]::new($ace.BinaryLength)
        $ace.GetBinaryForm($bytes, 0)
        $hash = [Convert]::ToHexStringLower([Security.Cryptography.SHA256]::HashData($bytes))
        $entries.Add($hash)
        if ($ace.IsInherited) { $inherited.Add($hash) }
    }
    return [ordered]@{
        owner = Get-P4kxMsiSecurityDigest $Descriptor.GetSddlForm('Owner')
        group = Get-P4kxMsiSecurityDigest $Descriptor.GetSddlForm('Group')
        dacl = Get-P4kxMsiSecurityDigest $Descriptor.GetSddlForm('Access')
        entries = Get-P4kxMsiSecurityDigest ($entries -join '')
        inherited = Get-P4kxMsiSecurityDigest ($inherited -join '')
        protected = $Descriptor.ControlFlags.HasFlag([Security.AccessControl.ControlFlags]::DiscretionaryAclProtected)
        autoInherited = $Descriptor.ControlFlags.HasFlag([Security.AccessControl.ControlFlags]::DiscretionaryAclAutoInherited)
        inheritRequired = $Descriptor.ControlFlags.HasFlag([Security.AccessControl.ControlFlags]::DiscretionaryAclAutoInheritRequired)
    }
}

function Format-P4kxMsiAclChange($Index, $Object, $Before, $After) {
    if ($Before -ceq $After -or !$Index.ContainsKey($Before) -or !$Index.ContainsKey($After)) { return }
    $old = $Index[$Before]
    $new = $Index[$After]
    $changes = foreach ($key in $old.Keys) {
        if ($old[$key] -ceq $new[$key]) { continue }
        if ($old[$key] -is [bool]) { "$key=$([int]$old[$key])->$([int]$new[$key])" }
        else { $key }
    }
    if ($changes) { "[P4KX-MSI-ACL] $Object $($changes -join ',')" }
}

function Get-P4kxMsiAclChanges($Index, $Before, $After) {
    Format-P4kxMsiAclChange $Index folder $Before.folder_acl_sha256 $After.folder_acl_sha256
    Format-P4kxMsiAclChange $Index shortcut $Before.shortcut.acl_sha256 $After.shortcut.acl_sha256
    for ($i=0; $i -lt [Math]::Min($Before.files.Count,$After.files.Count); $i++) {
        $old = $Before.files[$i]
        $new = $After.files[$i]
        if ($old.name -ceq $new.name) {
            Format-P4kxMsiAclChange $Index "file[$i]" $old.acl_sha256 $new.acl_sha256
        }
    }
}

<#
.SYNOPSIS
Forwards only bounded object labels and fixed permission differences from private worker stderr.
#>
function Get-P4kxMsiAclFailureDetail([string]$Text) {
    $field = '(?:owner|group|dacl|entries|inherited|(?:protected|autoInherited|inheritRequired)=(?:0->1|1->0))'
    $pattern = '(?m)^\[P4KX-MSI-ACL\] (?:folder|shortcut|file\[[0-9]{1,6}\]) ' + $field + '(?:,' + $field + '){0,7}(?=\r?$)'
    $lines = [regex]::Matches($Text, $pattern)
    if (!$lines.Count) { return }
    $limit = 8
    $visible = ($lines | Select-Object -First $limit -ExpandProperty Value) -join ' '
    if ($lines.Count -gt $limit) { $visible += " (+$($lines.Count - $limit) in lifecycle-worker-stderr.log)" }
    return " $visible"
}
