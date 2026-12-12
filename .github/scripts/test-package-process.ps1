param(
    [Parameter(Mandatory)][string]$Directory,
    [ValidateSet('success','failure','hang','inherit','hold','gui')][string]$Fixture
)
$ErrorActionPreference = 'Stop'

if ($Fixture -ceq 'success' -or $Fixture -ceq 'failure') {
    [IO.File]::WriteAllText((Join-Path $Directory "$Fixture.pid"), [string]$PID)
    if ([Console]::In.ReadToEnd().Length -ne 0) { exit 9 }
    [Console]::Out.Write('synthetic stdout')
    [Console]::Error.Write('synthetic stderr')
    if ($Fixture -ceq 'failure') { exit 37 }
    exit 0
}
if ($Fixture -ceq 'gui') {
    if ($env:P4KX_SMOKE_FRAMES -cne '3' -or $env:WGPU_BACKEND -cne 'metal') { exit 9 }
    [IO.File]::WriteAllText((Join-Path $Directory 'gui.pid'), [string]$PID)
    [Console]::Out.Write('synthetic frames completed')
    [Console]::Error.Write('synthetic GUI diagnostic')
    exit 0
}
if ($Fixture -ceq 'hang') {
    [IO.File]::WriteAllText((Join-Path $Directory 'hang.pid'),[string]$PID)
    Start-Sleep -Seconds 12
    exit 9
}
if ($Fixture -ceq 'hold') {
    [Console]::Out.Write('inherited stdout')
    [Console]::Error.Write('inherited stderr')
    [IO.File]::WriteAllText((Join-Path $Directory 'holder.pid'),[string]$PID)
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while ($clock.ElapsedMilliseconds -lt 12000 -and -not [IO.File]::Exists((Join-Path $Directory 'release'))) {
        Start-Sleep -Milliseconds 25
    }
    exit 0
}
if ($Fixture -ceq 'inherit') {
    $start = [Diagnostics.ProcessStartInfo]::new([Environment]::ProcessPath)
    $start.UseShellExecute = $false
    $start.CreateNoWindow = $true
    $start.WindowStyle = [Diagnostics.ProcessWindowStyle]::Hidden
    foreach ($argument in @('-NoLogo','-NoProfile','-NonInteractive','-File',$PSCommandPath,
        '-Directory',$Directory,'-Fixture','hold')) { $start.ArgumentList.Add($argument) }
    $holder = [Diagnostics.Process]::Start($start)
    try {
        $clock = [Diagnostics.Stopwatch]::StartNew()
        while (-not [IO.File]::Exists((Join-Path $Directory 'holder.pid'))) {
            if ($clock.ElapsedMilliseconds -ge 3000 -or $holder.HasExited) { exit 9 }
            Start-Sleep -Milliseconds 25
        }
        [Console]::Out.Write('parent is returning')
        [IO.File]::WriteAllText((Join-Path $Directory 'parent.pid'),[string]$PID)
        exit 0
    }
    finally { $holder.Dispose() }
}

if (-not $IsWindows) { throw 'The inherited writer fixture requires Windows.' }
if ([IO.Directory]::Exists($Directory)) { throw 'Use a fresh package process fixture directory.' }
[void][IO.Directory]::CreateDirectory($Directory)
. (Join-Path $PSScriptRoot 'package-process.ps1')
. (Join-Path $PSScriptRoot 'package-command-observation.ps1')
. (Join-Path $PSScriptRoot 'msi-diagnostic-phase.ps1')
$target = if ([Runtime.InteropServices.RuntimeInformation]::ProcessArchitecture -eq 'Arm64') {
    'aarch64-pc-windows-msvc'
} else { 'x86_64-pc-windows-msvc' }
$commands = @{
    success='cli/convert'
    failure='cli/list'
    hang='cli/extract'
    inherit='mcp/help'
}


function Invoke-Fixture([string]$Mode, [int]$Seconds, [scriptblock]$OnLaunched) {
    $arguments = @('-NoLogo','-NoProfile','-NonInteractive','-File',$PSCommandPath,
        '-Directory',$Directory,'-Fixture',$Mode)
    $folder = [IO.Directory]::CreateDirectory((Join-Path $Directory $Mode)).FullName
    $MsiPhaseContext = New-P4kxMsiPhaseContext $folder $target
    $owner = Start-P4kxMsiPhase $MsiPhaseContext "runtime/historical-upgrade/$($commands[$Mode])"
    $detailPhase = @{token=$owner}
    $failure = $null
    try {
        Invoke-P4kxPackageProcess ([Environment]::ProcessPath) $arguments $Directory (Join-Path $Directory "$Mode.log") -Seconds $Seconds -OnLaunched $OnLaunched -OnWaitPhase ${function:Move-P4kxPackageCommandPhase}
        if ($Mode -ceq 'success') {
            $xml = Join-Path $folder 'smoke.xml'
            [IO.File]::WriteAllText($xml, '<NativeSmoke><value>synthetic</value></NativeSmoke>')
            Assert-P4kxPackageConvertedXml $xml
            [IO.File]::WriteAllText($xml, '<NativeSmoke><value>incorrect</value></NativeSmoke>')
            $invalidXml = $null
            try { Assert-P4kxPackageConvertedXml $xml } catch { $invalidXml = $_.Exception.Message }
            if ($invalidXml -cne 'CLI CryXml conversion differs.') { throw 'Invalid XML was not diagnosed.' }
        }
    } catch {
        $failure = $_.Exception
        throw
    } finally { Stop-P4kxMsiPhase $MsiPhaseContext $owner -Failure $failure }
}

function Get-FixtureProcess([string]$Name) {
    $path = Join-Path $Directory "$Name.pid"
    if (-not [IO.File]::Exists($path)) { throw "The fixture did not start its $Name process." }
    $processId = [int][IO.File]::ReadAllText($path)
    Get-Process -Id $processId -ErrorAction SilentlyContinue
}

$cliLaunches = [Collections.Generic.List[int]]::new()
$stdout = Invoke-Fixture success 4 {
    param([int]$ProcessId)
    $cliLaunches.Add($ProcessId)
}
if ($cliLaunches.Count -ne 1 -or $cliLaunches[0] -ne [int][IO.File]::ReadAllText((Join-Path $Directory 'success.pid'))) {
    throw 'The CLI launch observation did not identify the actual child exactly once.'
}
if ($stdout -cne 'synthetic stdout' -or
    [IO.File]::ReadAllText((Join-Path $Directory 'success.log')).TrimEnd() -cne 'synthetic stdoutsynthetic stderr') {
    throw 'The helper did not preserve distinct stdout and the combined UTF-8 log.'
}

$failed = $null
try { Invoke-Fixture failure 4 | Out-Null }
catch { $failed = $_.Exception.Message }
if ($failed -cnotlike 'Packaged application exited 37:*' -or
    [IO.File]::ReadAllText((Join-Path $Directory 'failure.log')).TrimEnd() -cne 'synthetic stdoutsynthetic stderr') {
    throw 'Nonzero exit lost the actual exit code or combined log.'
}

$failed = $null
try { Invoke-Fixture hang 3 | Out-Null }
catch { $failed = $_.Exception.Message }
$owned = Get-FixtureProcess 'hang'
try {
    if ($failed -cnotlike 'Packaged application timed out:*' -or ($null -ne $owned -and -not $owned.HasExited)) {
        throw 'The directly owned process was not stopped after its runtime deadline.'
    }
}
finally { if ($null -ne $owned) { $owned.Dispose() } }

$failed = $null
$holder = $null
$parent = $null
try {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    try { Invoke-Fixture inherit 4 | Out-Null }
    catch { $failed = $_.Exception.Message }
    if ($failed -cnotlike 'Packaged application timed out:*stdout/stderr did not reach EOF' -or
        $clock.ElapsedMilliseconds -gt 7500) {
        throw "An inherited writer exceeded the output deadline or was classified incorrectly: $failed"
    }
    $holder = Get-FixtureProcess 'holder'
    $parent = Get-FixtureProcess 'parent'
    if ($null -eq $holder -or $holder.HasExited -or ($null -ne $parent -and -not $parent.HasExited)) {
        throw 'The fixture must retain a live writer after the packaged parent exited.'
    }
}
finally {
    [IO.File]::WriteAllText((Join-Path $Directory 'release'),'')
    if ($null -ne $parent) { $parent.Dispose() }
    if ($null -ne $holder) {
        try {
            if (-not $holder.WaitForExit(3000)) { throw 'The fixture writer did not stop after its release.' }
        }
        finally { $holder.Dispose() }
    }
}
foreach ($mode in 'success','failure','hang','inherit') {
    $events = [Collections.Generic.List[hashtable]]::new()
    $journal = Read-P4kxMsiPhaseJournal (Join-Path $Directory "$mode/phase-journal.jsonl") -ObservedEvents $events
    $children = @($events | Where-Object parent -EQ $events[0].id)
    $command = "runtime/historical-upgrade/$($commands[$mode])"
    if ($events[0].phase -cne $command) { throw "Unexpected command for $mode." }
    $stages = @($children | ForEach-Object { $_.phase.Substring($command.Length + 1) + '/' + $_.status })
    $expected = @('process-wait/begin')
    if ($mode -ceq 'hang') {
        $expected += 'process-wait/error'
    } else {
        $expected += 'process-wait/end','output-eof/begin'
        $expected += if ($mode -ceq 'inherit') { 'output-eof/error' } else { 'output-eof/end' }
    }
    if ($mode -ceq 'success') { $expected += 'xml-validate/begin','xml-validate/end','xml-validate/begin','xml-validate/error' }
    $pidFile = if ($mode -ceq 'inherit') { 'parent.pid' } else { "$mode.pid" }
    $recorded = $children[0].native_client
    $closed = $children[1].native_client
    $exitCode = switch ($mode) { 'hang' { $null } 'failure' { 37 } default { 0 } }
    if (-not $journal.complete -or $journal.active.Count -ne 0 -or ($stages -join '|') -cne ($expected -join '|') -or
        $recorded.pid -ne [int][IO.File]::ReadAllText((Join-Path $Directory $pidFile)) -or
        $recorded.started_utc_ms -le 0 -or $recorded.pid -ne $closed.pid -or
        $recorded.started_utc_ms -ne $closed.started_utc_ms -or $null -ne $recorded.exit_code -or
        $exitCode -ne $closed.exit_code -or @($children | Select-Object -Skip 2 | Where-Object { $_.ContainsKey('native_client') }).Count) {
        throw "The $mode journal lost its owning process, wait result, or validation phase."
    }
}

$successEvents = @(Get-Content -LiteralPath (Join-Path $Directory 'success/phase-journal.jsonl'))
foreach ($property in 'pid','started_utc_ms') {
    $changed = $successEvents.Clone()
    $end = $changed[2] | ConvertFrom-Json -AsHashtable
    $end.native_client[$property]++
    $changed[2] = $end | ConvertTo-Json -Depth 4 -Compress
    $path = Join-Path $Directory "mismatched-$property.jsonl"
    [IO.File]::WriteAllLines($path, $changed)
    $errorText = $null
    try { Read-P4kxMsiPhaseJournal $path | Out-Null } catch { $errorText = $_.Exception.Message }
    if ($errorText -cne 'Native process identity changed during its wait.') { throw "Accepted an unrelated $property at process exit." }
}

foreach ($verb in 'version', 'help') {
    $folder = [IO.Directory]::CreateDirectory((Join-Path $Directory $verb)).FullName
    $MsiPhaseContext = New-P4kxMsiPhaseContext $folder $target
    $owner = Start-P4kxMsiPhase $MsiPhaseContext "runtime/installed/cli/$verb"
    $detailPhase = @{token=$owner}
    $observed = @{}
    $null = Invoke-P4kxPackageProcess ([Environment]::ProcessPath) @("--$verb") $folder (Join-Path $folder 'output.log') -OnWaitPhase {
        param([string]$Name, [Diagnostics.Process]$Child, [Exception]$Failure)
        if ($Name -ceq 'process-wait') {
            if (!$Child.WaitForExit(4000)) { throw "The $verb fixture did not exit before observation." }
            $observed.pid = $Child.Id
        }
        Move-P4kxPackageCommandPhase $Name $Child $Failure
    }
    Stop-P4kxMsiPhase $MsiPhaseContext $owner
    $events = [Collections.Generic.List[hashtable]]::new()
    $journal = Read-P4kxMsiPhaseJournal (Join-Path $folder 'phase-journal.jsonl') -ObservedEvents $events
    $end = $events[2]
    if (!$journal.complete -or $end.phase -cne "$($owner.phase)/process-wait" -or $end.status -cne 'end' -or
        $end.native_client.pid -ne $observed.pid -or $end.native_client.started_utc_ms -le 0 -or
        $null -eq $end.native_client.exit_code -or $end.native_client.exit_code -ne 0) {
        throw "A short-lived $verb child lost its identity or exit code."
    }
}

$guiArguments = @('-NoLogo','-NoProfile','-NonInteractive','-File',$PSCommandPath,
    '-Directory',$Directory,'-Fixture','gui')
$observed = [Collections.Generic.List[int]]::new()
$guiWaits = [Collections.Generic.List[string]]::new()
Invoke-P4kxPackageGuiSmoke ([Environment]::ProcessPath) $guiArguments $Directory 'macos' -OnLaunched {
    param([int]$ProcessId)
    $observed.Add($ProcessId)
} -OnWaitPhase {
    param([string]$Name, [Diagnostics.Process]$Child, [Exception]$Failure)
    if ($Failure -or $Child.Id -ne $observed[0]) { throw 'Unexpected GUI wait owner or failure.' }
    $guiWaits.Add($Name)
}
if (($guiWaits -join '|') -cne 'process-wait|output-eof|') { throw 'Missing or reordered GUI waits.' }
if ($observed.Count -ne 1 -or $observed[0] -ne [int][IO.File]::ReadAllText((Join-Path $Directory 'gui.pid'))) {
    throw 'The GUI launch observation did not identify the actual child exactly once.'
}
if ([IO.File]::ReadAllText((Join-Path $Directory 'gui.log')).TrimEnd() -cne 'synthetic frames completedsynthetic GUI diagnostic') {
    throw 'The GUI wrapper did not retain its configured environment and combined log.'
}
'PASS: stdout/logs, exit 37, owned-process and inherited-writer timeouts, and GUI environment/logs.'
