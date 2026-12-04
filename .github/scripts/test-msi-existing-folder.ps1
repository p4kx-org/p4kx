# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

param([Parameter(Mandatory)][string]$Directory)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'msi-existing-folder.ps1')

function Assert-FolderFailure([scriptblock]$Action, [string]$Expected) {
    try { & $Action } catch {
        if (!$_.Exception.Message.Contains($Expected)) { throw }
        return
    }
    throw "Accepted invalid folder fixture ($Expected)."
}

$root = (New-Item -ItemType Directory -Path $Directory).FullName
$folder = Join-Path $root 'P4KX'
$index = @{}
$report = Join-Path $root 'public.log'
$descriptor = New-P4kxExistingMsiFolder $folder $index
Assert-P4kxExistingMsiFolder $folder $index $descriptor $report
$acl = Get-Acl -LiteralPath $folder
$raw = [Security.AccessControl.RawSecurityDescriptor]::new($acl.GetSecurityDescriptorBinaryForm(), 0)
$auto = $raw.ControlFlags.HasFlag([Security.AccessControl.ControlFlags]::DiscretionaryAclAutoInherited)
if ($index[$descriptor].autoInherited -ne $auto) { throw 'Auto-inheritance differs from the raw descriptor.' }
$acl.SetAccessRuleProtection(!$acl.AreAccessRulesProtected, $true)
Set-Acl -LiteralPath $folder -AclObject $acl
Assert-FolderFailure { Assert-P4kxExistingMsiFolder $folder $index $descriptor $report } 'security descriptor changed'

$marker = New-P4kxForeignMsiFile $folder
Assert-P4kxForeignMsiFile $marker -OnlyEntry
$null = New-P4kxForeignMsiFile $folder
Assert-FolderFailure { Assert-P4kxForeignMsiFile $marker -OnlyEntry } 'Unexpected entry'
[IO.File]::WriteAllText($marker.path, 'changed')
Assert-FolderFailure { Assert-P4kxForeignMsiFile $marker } 'Foreign content changed'

$log = Join-Path $root 'rollback.log'
$lines = @('Action ended 00:00:00: InstallExecute. Return value 1.', 'Action ended 00:00:01: P4kxRollbackProbe. Return value 3.', 'Rollback')
$lines | Set-Content -LiteralPath $log
Assert-P4kxPostExecuteRollback $log
foreach ($line in $lines[0..1]) {
    $lines | Where-Object { $_ -cne $line } | Set-Content -LiteralPath $log
    Assert-FolderFailure { Assert-P4kxPostExecuteRollback $log } 'post-execute MSI rollback'
}

function Invoke-P4kxMsiexec {
    Write-Host 'private-canary'
    throw 'MSI exited 1603, expected 0 (private-canary)'
}
$run = @{directory=$root; report=$report}
$console = Assert-FolderFailure { Invoke-P4kxFolderMsi $run install @('/i','mock') } 'MSI exited 1603' 6>&1
$public = Get-Content -LiteralPath $report -Raw
if ($public -match 'private-canary|S-1-' -or ($console -join ' ') -match 'private-canary' -or
    $public -notmatch 'exited 1603, expected 0' -or $public -notmatch 'P4KX-MSI-ACL') {
    throw 'Public diagnostics must retain only safe phase and permission outcomes.'
}

$hostKind = $env:RUNNER_ENVIRONMENT
try {
    $env:RUNNER_ENVIRONMENT = 'self-hosted'
    Assert-FolderFailure { & (Join-Path $PSScriptRoot 'check-msi-existing-folder.ps1') } 'disposable Windows runner'
} finally { $env:RUNNER_ENVIRONMENT = $hostKind }
'PASS: existing-folder security, foreign data, rollback and host refusal without installing a package.'
