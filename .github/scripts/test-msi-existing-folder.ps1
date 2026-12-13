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
$engine = 'MSI (s) (44:D8) [00:00:01:725]: Executing op: '
$lines = @(
    'Action ended 00:00:00: InstallExecute. Return value 1.',
    'Action ended 00:00:01: P4kxRollbackProbe. Return value 3.',
    ($engine + 'CustomActionRollback(Action=P4kxPathRollback,ActionType=9474)'),
    ($engine + 'CustomActionRollback(Action=P4kxPathNotifyRollback,ActionType=9538)'),
    'Action ended 00:00:02: INSTALL. Return value 3.'
)
@($lines[0], 'Unrelated record', $lines[1], $lines[2], $lines[3],
    'CustomAction P4kxPathNotifyRollback returned actual error code 1610612993 but will be translated to success due to continue marking',
    $lines[4]) | Set-Content -LiteralPath $log
Assert-P4kxPostExecuteRollback $log

function Assert-RejectedRollback([string[]]$Records) {
    $Records | Set-Content -LiteralPath $log
    Assert-FolderFailure { Assert-P4kxPostExecuteRollback $log } 'post-execute MSI rollback'
}

for ($i = 0; $i -lt $lines.Count; $i++) {
    Assert-RejectedRollback ($lines | Where-Object { $_ -cne $lines[$i] })
    if ($i -gt 0) {
        $reversed = $lines.Clone()
        $reversed[$i-1], $reversed[$i] = $reversed[$i], $reversed[$i-1]
        Assert-RejectedRollback $reversed
    }
}
foreach ($misleading in @(
    'Rollback',
    ($engine + 'RollbackInfo(,RollbackAction=Rollback)'),
    ($engine + 'ActionStart(Name=P4kxPathRollback,,)'),
    $lines[2].Replace('P4kxPathRollback', 'AnotherRollback'),
    ('Property(S): CopiedText = ' + $lines[2])
)) {
    Assert-RejectedRollback @($lines[0], $lines[1], $misleading, $lines[3], $lines[4])
}
foreach ($misleading in @(
    $lines[3].Replace('CustomActionRollback', 'CustomActionSchedule'),
    $lines[3].Replace('P4kxPathNotifyRollback', 'P4kxPathNotifyCommit'),
    ('Property(S): CopiedText = ' + $lines[3])
)) {
    Assert-RejectedRollback @($lines[0], $lines[1], $lines[2], $misleading, $lines[4])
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
