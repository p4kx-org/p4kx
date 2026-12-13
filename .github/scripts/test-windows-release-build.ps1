# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

param(
    [Parameter(Mandatory)][string] $Directory,
    [ValidateSet('success','failure','timeout','child')][string] $Fixture
)

$ErrorActionPreference = 'Stop'
if ($Fixture) {
    if ($Fixture -ceq 'child') { Start-Sleep -Seconds 20; exit 0 }
    if ($Fixture -ceq 'failure') { exit 37 }
    if ($Fixture -ceq 'success') { exit 0 }

    $start = [Diagnostics.ProcessStartInfo]::new([Environment]::ProcessPath)
    $start.UseShellExecute = $false
    foreach ($argument in @('-NoLogo','-NoProfile','-NonInteractive','-File',$PSCommandPath,
        '-Directory',$Directory,'-Fixture','child')) { $start.ArgumentList.Add($argument) }
    $child = [Diagnostics.Process]::Start($start)
    try { [IO.File]::WriteAllText((Join-Path $Directory 'child.pid'), [string]$child.Id) }
    finally { $child.Dispose() }
    Start-Sleep -Seconds 20
    exit 0
}

. (Join-Path $PSScriptRoot 'windows-release-build.ps1')
if ([IO.Directory]::Exists($Directory)) { throw 'The Windows release build fixture needs a fresh directory.' }
$null = New-Item -ItemType Directory -Path $Directory
$target = if ([Runtime.InteropServices.RuntimeInformation]::OSArchitecture -eq 'Arm64') {
    'aarch64-pc-windows-msvc'
} else { 'x86_64-pc-windows-msvc' }

foreach ($case in @('success','failure','timeout')) {
    $root = Join-Path $Directory $case
    $null = New-Item -ItemType Directory -Path $root
    $expectedBudget = if ($case -ceq 'timeout') { 4 } else { 10 }
    $evidence = New-P4kxWindowsReleaseBuildEvidence $target ('a' * 40) '123' '1' ([DateTimeOffset]::UtcNow.AddSeconds($expectedBudget))
    $arguments = @('-NoLogo','-NoProfile','-NonInteractive','-File',$PSCommandPath,'-Directory',$root,'-Fixture',$case)
    $failure = $null
    try {
        Invoke-P4kxWindowsReleaseBuild -Executable ([Environment]::ProcessPath) -Arguments $arguments -WorkingDirectory $root -EvidenceDirectory $root -Evidence $evidence -ProgressMilliseconds 250
    }
    catch { $failure = $_.Exception.Message }
    $events = @(Get-Content -LiteralPath (Join-Path $root 'progress.jsonl') | ConvertFrom-Json)
    if ($events[0].state -cne 'starting' -or $events[1].state -cne 'running' -or
        @($events | Where-Object { $_.target -cne $target -or $_.revision -cne ('a' * 40) -or $_.run -cne '123' -or $_.attempt -cne '1' }).Count -ne 0) {
        throw "$case did not retain bound launch and process evidence."
    }
    $terminal = $events[-1]
    switch ($case) {
        'success' {
            if ($failure -or $terminal.state -cne 'succeeded' -or $terminal.exit_code -ne 0) {
                throw 'The successful release build evidence has a different outcome.'
            }
        }
        'failure' {
            if ($failure -cnotlike '*exit code 37.' -or $terminal.state -cne 'failed' -or $terminal.exit_code -ne 37) {
                throw 'The failed release build evidence lost the exact exit code.'
            }
        }
        'timeout' {
            $childId = [int][IO.File]::ReadAllText((Join-Path $root 'child.pid'))
            if ($failure -cnotlike '*exhausted its producer deadline.' -or $terminal.state -cne 'timeout' -or
                $null -ne $terminal.exit_code -or $events[-2].state -cne 'terminating' -or
                @($events | Where-Object state -CEQ 'running').Count -lt 2 -or
                (Get-Process -Id $childId,$terminal.pid -ErrorAction SilentlyContinue)) {
                throw 'The timed-out release build lost liveness evidence or left an owned process running.'
            }
        }
    }
}
'PASS: Windows release build retains exact success, failure and timeout evidence and terminates its synthetic process tree.'
