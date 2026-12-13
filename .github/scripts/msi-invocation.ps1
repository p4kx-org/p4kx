$ErrorActionPreference = 'Stop'

<#
.SYNOPSIS
Resolves an existing MSI file from the PowerShell location to its native absolute path.
#>
function Resolve-P4kxMsiInput {
    param([Parameter(Mandatory)][string]$Path)
    $resolved = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Path)
    $file = Get-Item -LiteralPath $resolved
    if ($file.PSIsContainer -or $file.Extension -ine '.msi') { throw 'Installer input must be an existing MSI file.' }
    return $file.FullName
}

<#
.SYNOPSIS
Builds a bounded installer command with either quiet or package-selected UI.
#>
function New-P4kxMsiexecStartInfo {
    param([string[]]$Arguments, [string]$Log, [switch]$PackageUI)
    $start = [Diagnostics.ProcessStartInfo]::new('msiexec.exe')
    $start.UseShellExecute = $false
    $start.CreateNoWindow = $true
    $start.WindowStyle = [Diagnostics.ProcessWindowStyle]::Hidden
    foreach ($argument in $Arguments) { $start.ArgumentList.Add($argument) }
    if (-not $PackageUI) { $start.ArgumentList.Add('/qn') }
    foreach ($argument in '/norestart', '/l*v!', $Log) { $start.ArgumentList.Add($argument) }
    return $start
}

<#
.SYNOPSIS
Extracts only installer action names and return codes from the PATH binding sequence.
#>
function Get-P4kxMsiBindingTrace([string]$Log) {
    $actions = 'P4kxPathReserve|P4kxResetBindingSearch|AppSearch|P4kxCaptureBinding|P4kxClearBindingSearch|P4kxPathRequireBinding|P4kxPathSealEnsure'
    $pattern = '^Action ended [0-9:]+: (' + $actions + ')\. Return value ([0-9])\.$'
    foreach ($line in [IO.File]::ReadLines($Log)) {
        if ($line -cmatch $pattern) { '{0}={1}' -f $Matches[1], $Matches[2] }
    }
}

<#
.SYNOPSIS
Requires successful capture between reservation and sealing on a normal first install.
#>
function Assert-P4kxInitialMsiBinding([string]$Log) {
    $trace = (Get-P4kxMsiBindingTrace $Log) -join ','
    $expected = 'P4kxPathReserve=1,P4kxResetBindingSearch=1,AppSearch=1,P4kxCaptureBinding=1,P4kxClearBindingSearch=1,P4kxPathSealEnsure=1'
    if ($trace -cne $expected) { throw "Initial MSI PATH sequence did not complete in order. Actions [$trace]" }
    Write-Host "Initial MSI PATH sequence verified [$trace]"
}
