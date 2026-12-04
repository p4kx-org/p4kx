# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors
param([string]$Target)
$ErrorActionPreference='Stop'
if ($env:RUNNER_ENVIRONMENT -cne 'github-hosted' -or !$IsWindows -or
    $env:GITHUB_REF -cne 'refs/heads/codex/msi-rollback-descriptors-47409398420') { throw 'Disposable host required' }
. "$PSScriptRoot/msi-database.ps1"
$root=$env:RUNNER_TEMP
$msi="$root/native/package/P4KX-0.5.0-$Target.msi"
$folder=Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'Programs/P4KX'
$link=Join-Path ([Environment]::GetFolderPath('Programs')) 'P4KX.lnk'
if ((Test-Path $folder) -or (Test-Path $link)) { throw 'Expected clean profile' }
$aliases=@{}
$aliases[[Security.Principal.WindowsIdentity]::GetCurrent().User.Value]='user'
$aliases['S-1-5-18']='system'
$aliases['S-1-5-32-544']='administrators'
$aliases['S-1-3-0']='creator-owner'
function AliasOf($Sid) {
    if (!$aliases.ContainsKey($Sid.Value)) { $aliases[$Sid.Value]="other-$($aliases.Count)" }
    return $aliases[$Sid.Value]
}
function Describe($Path) {
    $acl=Get-Acl -LiteralPath $Path
    $sd=[Security.AccessControl.RawSecurityDescriptor]::new($acl.GetSecurityDescriptorBinaryForm(),0)
    $rules=foreach($ace in $sd.DiscretionaryAcl) {
        $bytes=[byte[]]::new($ace.BinaryLength)
        $ace.GetBinaryForm($bytes,0)
        "$($ace.AceType) $($ace.AceFlags) $($ace.AccessMask) $(AliasOf $ace.SecurityIdentifier) $([Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($bytes)))"
    }
    return (@{owner=AliasOf $sd.Owner;group=AliasOf $sd.Group;flags=$sd.ControlFlags.ToString();rules=@($rules)}|ConvertTo-Json -Compress)
}
function Observe {
    $map=@{}
    $child=Join-Path $folder 'inheritance.observation'
    $null=New-Item -ItemType File -Path $child
    try {
        $map.directory=Describe $folder
        $map.parent=Describe (Split-Path $folder)
        $map.shortcut=Describe $link
        foreach($f in Get-ChildItem -Force -LiteralPath $folder -File) { $map[$f.Name]=Describe $f.FullName }
        $id=& fsutil file queryfileid $folder
        Write-Host "directory identity $id"
        return $map
    } finally { Remove-Item -LiteralPath $child }
}
function InstallStep($Action,$File,$Name,$Expected) {
    $log=[IO.Path]::GetFullPath("$root/$Name.log")
    if ($File -notmatch '^\{') { $File=(Get-Item -LiteralPath $File).FullName }
    Write-Host "MSI $Action $Name"
    $p=Start-Process msiexec.exe -WindowStyle Hidden -PassThru -Wait -ArgumentList @($Action,('"'+$File+'"'),'/qn','/norestart','/l*v',('"'+$log+'"'))
    if ($p.ExitCode -ne $Expected) {
        Select-String -Path $log -Pattern 'Error [0-9]+|Return value 3' | Select-Object -First 8 | ForEach-Object Line
        throw "$Name exit $($p.ExitCode)" }
    if ($Expected -eq 1603 -and !(Select-String -LiteralPath $log -Quiet -Pattern 'Action ended .*P4kxRollbackProbe\. Return value 3\.')) { throw 'Rollback probe did not run' }
}
function Protect-UpgradeFolders($File) {
    $installer = New-Object -ComObject WindowsInstaller.Installer
    $database = Invoke-P4kxComMethod $installer 'OpenDatabase' @([IO.Path]::GetFullPath($File), 1)
    $summary = $null
    try {
        $queries = @()
        $sequence = 3401
        foreach ($directory in 'APPLICATIONFOLDER','UserPrograms') {
            $property = if ($directory -eq 'APPLICATIONFOLDER') { 'P4kxCleanupApplication' } else { 'P4kxCleanupPrograms' }
            $action = 'Set' + $property
            $queries += ('UPDATE `RemoveFile` SET `DirProperty` = ''{0}'' WHERE `DirProperty` = ''{1}''' -f $property,$directory)
            $queries += ('INSERT INTO `CustomAction` (`Action`, `Type`, `Source`, `Target`) VALUES (''{0}'', 51, ''{1}'', ''[{2}]'')' -f $action,$property,$directory)
            $queries += ('INSERT INTO `InstallExecuteSequence` (`Action`, `Condition`, `Sequence`) VALUES (''{0}'', ''NOT UPGRADINGPRODUCTCODE AND $Application = 2'', {1})' -f $action,$sequence)
            $sequence++
        }
        $existing=@(Read-P4kxMsiRows $database 'SELECT `Name` FROM `_Tables` WHERE `Name` = ''CreateFolder''' 1)
        if (!$existing.Count) {
            $queries += 'CREATE TABLE `CreateFolder` (`Directory_` CHAR(72) NOT NULL, `Component_` CHAR(72) NOT NULL PRIMARY KEY `Directory_`, `Component_`)'
        }
        foreach ($directory in 'APPLICATIONFOLDER','UserPrograms') {
            $queries += ('INSERT INTO `CreateFolder` (`Directory_`, `Component_`) VALUES (''{0}'', ''Application'')' -f $directory)
        }
        foreach ($action in 'RemoveFolders','CreateFolders') {
            $queries += ('DELETE FROM `InstallExecuteSequence` WHERE `Action` = ''{0}''' -f $action)
        }
        $queries += 'INSERT INTO `InstallExecuteSequence` (`Action`, `Condition`, `Sequence`) VALUES (''RemoveFolders'', ''NOT UPGRADINGPRODUCTCODE'', 3600)'
        $queries += 'INSERT INTO `InstallExecuteSequence` (`Action`, `Condition`, `Sequence`) VALUES (''CreateFolders'', ''NOT WIX_UPGRADE_DETECTED'', 3700)'
        foreach ($query in $queries) {
            $view = Invoke-P4kxComMethod $database 'OpenView' @($query)
            try { [void](Invoke-P4kxComMethod $view 'Execute' @()) }
            finally { [void](Invoke-P4kxComMethod $view 'Close' @()); Close-P4kxComObject $view }
        }
        $summary = Get-P4kxComProperty $database 'SummaryInformation' @(1)
        $package = "{$([guid]::NewGuid())}"
        [void]$summary.GetType().InvokeMember('Property', [Reflection.BindingFlags]::SetProperty, $null, $summary, @(9, $package))
        Set-P4kxMsiPrivatePackageCode $database $package
        [void](Invoke-P4kxComMethod $summary 'Persist' @())
        [void](Invoke-P4kxComMethod $database 'Commit' @())
    } finally { Close-P4kxComObject $summary; Close-P4kxComObject $database; Close-P4kxComObject $installer }
}
Protect-UpgradeFolders $msi
Protect-UpgradeFolders "$root/native/validation/next.msi"
$next="$root/native/validation/next.msi"
New-P4kxRollbackMsi $next "$root/rollback.msi"
$null=[IO.Directory]::CreateDirectory($folder)
$acl=Get-Acl -LiteralPath $folder
$user=[Security.Principal.WindowsIdentity]::GetCurrent().User
$acl.SetOwner($user)
$acl.AddAccessRule([Security.AccessControl.FileSystemAccessRule]::new($user,'ReadAttributes','Allow'))
Set-Acl -LiteralPath $folder -AclObject $acl
$seeded=Describe $folder
InstallStep /i $msi first 0
InstallStep /fa (Get-P4kxMsiMetadata $msi).product repair 0
$before=Observe
Write-Host "initial custom preserved=$($seeded -ceq $before.directory)"
$beforeId=& fsutil file queryfileid $folder
InstallStep /i "$root/rollback.msi" rollback 1603
$after=Observe
$afterId=& fsutil file queryfileid $folder
$changed=@($before.Keys | Where-Object { $before[$_] -cne $after[$_] })
$equal=!$changed.Count -and $before.Count -eq $after.Count -and $seeded -ceq $before.directory
Write-Host "same directory=$($beforeId -ceq $afterId)"
Write-Host "rollback identical=$equal count=$($before.Count) changed=$($changed -join ',')"
Write-Host "original $($before.directory)"
Write-Host "restored $($after.directory)"
Select-String -LiteralPath "$root/rollback.log" -Pattern 'FolderRemove\(|FolderCreate\(|ActionStart\(Name=Remove(Files|Folders)' | ForEach-Object { $_.Line -replace 'C:\\Users\\[^\\]+','USER' }
InstallStep /i $next upgrade 0
InstallStep /x (Get-P4kxMsiMetadata $next).product upgraded 0
Write-Host "upgraded folder remains=$(Test-Path $folder)"
$upgradedRetained=Test-Path $folder
$parent=Split-Path $folder
$outer=Join-Path $parent "unrelated-$([guid]::NewGuid()).txt"
$inner=Join-Path $folder 'foreign.txt'
$original=[guid]::NewGuid().ToString()
$null=[IO.Directory]::CreateDirectory($parent)
[IO.File]::WriteAllText($outer,$original)
foreach($keep in $false,$true) {
    $null=[IO.Directory]::CreateDirectory($folder)
    if ($keep) { [IO.File]::WriteAllText($inner,$original) }
    InstallStep /i $msi "install-$keep" 0
    try {
        if (!(Test-Path $link) -or !(Test-Path (Join-Path $folder 'p4kx.exe'))) { throw 'Missing installed payload' }
    } finally { InstallStep /x (Get-P4kxMsiMetadata $msi).product "uninstall-$keep" 0 }
    $retained=Test-Path $folder
    $outerOk=[IO.File]::ReadAllText($outer) -ceq $original
    $innerOk=!$keep -or ((Test-Path $inner) -and [IO.File]::ReadAllText($inner) -ceq $original)
    $extra=if ($retained) { @(Get-ChildItem -Force -LiteralPath $folder | Where-Object FullName -ne $inner).Count } else { 0 }
    Write-Host "cleanup foreign=$keep retained=$retained parentData=$outerOk userData=$innerOk extra=$extra shortcut=$(Test-Path $link)"
    if (!$outerOk -or !$innerOk -or $extra -or (Test-Path $link)) { throw 'Unexpected removal or leftover' }
    if (!$keep) { $emptyRetained=$retained }
}
if ($emptyRetained) { throw 'Pre-existing empty directory remains' }
if (!$equal -or $upgradedRetained) { throw 'Upgrade lifecycle failed' }
