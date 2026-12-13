# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

. (Join-Path $PSScriptRoot 'windows-gui-repeat-input.ps1')
. (Join-Path $PSScriptRoot 'package-process.ps1')

<#
.SYNOPSIS
Creates a new bounded diagnostic record outside the application profile.
#>
function Write-P4kxGuiObservation {
    param([string]$Path, $Identity, [int]$Index, [string]$Phase, $Result)
    $record = [ordered]@{
        schema=1; role='windows-gui-repeat'; diagnostic_only=$true
        identity=$Identity; index=$Index; phase=$Phase
        observed_utc=[DateTimeOffset]::UtcNow.ToString('o')
    }
    if ($Result) { $record.result = $Result }
    $bytes = [Text.Encoding]::UTF8.GetBytes(($record | ConvertTo-Json -Compress -Depth 5))
    if ($bytes.Length -gt 4KB) { throw 'GUI observation exceeds the diagnostic size limit.' }
    $file = [IO.File]::Open($Path, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write)
    try { $file.Write($bytes, 0, $bytes.Length) } finally { $file.Dispose() }
}

<#
.SYNOPSIS
Requires the matching preparation or a completed preceding launch on this host.
#>
function Assert-P4kxGuiObservation {
    param([string]$Path, $Identity, [int]$Index, [string]$Phase)
    if (!(Test-Path -LiteralPath $Path -PathType Leaf)) { throw 'The required GUI observation is missing.' }
    $file = Get-Item -LiteralPath $Path -Force -ErrorAction Stop
    if ($file.Length -gt 4KB -or ($file.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw 'Invalid GUI diagnostic file.'
    }
    $record = Get-Content -Raw -LiteralPath $Path | ConvertFrom-Json -AsHashtable -DateKind String
    if ($record.role -cne 'windows-gui-repeat' -or ![object]::Equals($record.schema,1L) -or
        ![object]::Equals($record.diagnostic_only,$true) -or ![object]::Equals($record.index,[long]$Index) -or
        ![object]::Equals($record.phase,$Phase) -or
        ($record.identity | ConvertTo-Json -Depth 4 -Compress) -cne ($Identity | ConvertTo-Json -Depth 4 -Compress)) {
        throw 'GUI launch and prior observation differ.'
    }
    if ($Phase -ceq 'after' -and ($record.result.status -cne 'completed' -or
        ![object]::Equals($record.result.launched,$true) -or ![object]::Equals($record.result.exit_code,0L))) {
        throw 'The previous GUI launch did not finish successfully.'
    }
}

<#
.SYNOPSIS
Runs a three-frame smoke with one deadline for process exit and both discarded streams.
#>
function Invoke-P4kxGuiDiagnosticProcess {
    param([string]$Executable, [string]$Profile, [Collections.IDictionary]$Graphics, $Result, [int]$LimitMs=120000)
    if (Test-Path -LiteralPath $Profile) { throw 'GUI profile must be fresh.' }
    $null = New-Item -ItemType Directory -Path $Profile -ErrorAction Stop
    $process = New-P4kxPackageProcess -Executable $Executable -Arguments @() -Directory $Profile
    $outReader = $errReader = $null
    $timer = [Diagnostics.Stopwatch]::StartNew()
    try {
        $environment = $process.StartInfo.Environment
        foreach ($key in @($environment.Keys)) {
            if ($key -match '^(ACTIONS_|GITHUB_|GH_TOKEN$)') { [void]$environment.Remove($key) }
        }
        foreach ($key in $Graphics.Keys) {
            [void]$environment.Remove($key)
            if ($null -ne $Graphics[$key]) { $environment[$key] = $Graphics[$key] }
        }
        $environment['P4KX_SMOKE_FRAMES'] = '3'
        $Result.stage = 'launch'
        $Result.requested_utc = [DateTimeOffset]::UtcNow.ToString('o')
        $Result.launched = $process.Start()
        if (!$Result.launched) { throw 'GUI diagnostic process did not start.' }
        $outReader = $process.StandardOutput
        $errReader = $process.StandardError
        $stdout = $outReader.BaseStream.CopyToAsync([IO.Stream]::Null)
        $stderr = $errReader.BaseStream.CopyToAsync([IO.Stream]::Null)
        $track = {
            param($Name, $Child)
            if ($Name) { $Result.stage = $Name }
            if ($Name -ceq 'output-eof') { $Result.exit_code = $Child.ExitCode }
        }
        Wait-P4kxPackageCompletion $process $timer $LimitMs @($stdout,$stderr) 'GUI exit timeout.' 'GUI stream timeout.' $track
        $Result.stage = 'exit'
        if ($Result.exit_code -ne 0) { throw 'GUI diagnostic returned a nonzero exit code.' }
    } finally {
        try { Close-P4kxPackageProcess $process $Result.launched 'Diagnostic GUI' $outReader $errReader }
        catch { $Result.stage = 'cleanup'; throw }
        finally { $Result.elapsed_ms = $timer.ElapsedMilliseconds }
    }
    $Result.status = 'completed'
}

<#
.SYNOPSIS
Separates admission from execution so each launch has an independently uploadable checkpoint.
#>
function Invoke-P4kxGuiRepeat {
    param([string]$Mode, [int]$Index, [string]$Phase)
    $platform = Get-P4kxPlatform $env:P4KX_TARGET
    $identity = Get-P4kxGuiHostIdentity $platform $Mode
    $root = Join-Path $env:P4KX_PACKAGE_TASK 'gui-repeat'
    $folder = Join-Path $root 'evidence'
    $payload = Join-Path $root 'payload'
    $first = $Phase -ceq 'prepare' -and $Index -eq 1
    if ($first) {
        $null = New-Item -ItemType Directory -Path $root -ErrorAction Stop
        $null = New-Item -ItemType Directory -Path $folder -ErrorAction Stop
    }
    $identity.package = Get-P4kxGuiPayloadIdentity $platform $payload $first
    $before = Join-Path $folder "$Index-before.json"
    $after = Join-Path $folder "$Index-after.json"
    if ($Phase -ceq 'prepare') {
        if (!$first) {
            $previous = $Index - 1
            Assert-P4kxGuiObservation (Join-Path $folder "$previous-after.json") $identity $previous 'after'
        }
        Write-P4kxGuiObservation $before $identity $Index 'before' $null
        return
    }
    Assert-P4kxGuiObservation $before $identity $Index 'before'
    if (Test-Path -LiteralPath $after) { throw 'GUI launch already recorded.' }
    $result = [ordered]@{
        status='failed'; stage='profile'; requested_utc=$null
        launched=$false; exit_code=$null; elapsed_ms=$null
    }
    try {
        Invoke-P4kxGuiDiagnosticProcess (Join-Path $payload 'p4kx-gui.exe') (Join-Path $root "profile-$Index") $identity.graphics $result
    } finally {
        Write-P4kxGuiObservation $after $identity $Index 'after' $result
    }
}
