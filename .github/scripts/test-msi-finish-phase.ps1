param(
    [Parameter(Mandatory)][string]$Directory,
    [ValidateSet('test','return','hold','worker','fail')][string]$Mode='test'
)
$ErrorActionPreference = 'Stop'
$release = Join-Path $Directory 'release'
$receiptPath = Join-Path $Directory 'process.json'
if ($Mode -ceq 'worker') {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while (-not [IO.File]::Exists($release) -and $clock.ElapsedMilliseconds -lt 15000) {
        Start-Sleep -Milliseconds 20
    }
    return
}
if ($Mode -cne 'test') {
    [Console]::Out.WriteLine("Harmless phase $Mode stdout.")
    [Console]::Error.WriteLine("Harmless phase $Mode stderr.")
    if ($Mode -ceq 'fail') { exit 7 }
    $workerArguments = @(
        '-NoLogo','-NoProfile','-NonInteractive','-File',('"' + $PSCommandPath + '"'),
        '-Directory',('"' + $Directory + '"'),'-Mode','worker'
    )
    $caller = [Diagnostics.Process]::GetCurrentProcess()
    try {
        $worker = Start-Process -FilePath ([Environment]::ProcessPath) -ArgumentList $workerArguments -WindowStyle Hidden -PassThru
        try {
            $receipt = @{
                caller_pid=$caller.Id; caller_ticks=$caller.StartTime.ToUniversalTime().Ticks
                worker_pid=$worker.Id; worker_ticks=$worker.StartTime.ToUniversalTime().Ticks
            } | ConvertTo-Json -Compress
            [IO.File]::WriteAllText($receiptPath,$receipt)
            if ($Mode -ceq 'hold') { Start-Sleep -Seconds 12 }
        } finally { $worker.Dispose() }
    } finally { $caller.Dispose() }
    return
}

. (Join-Path $PSScriptRoot 'msi-observer-finish-phase.ps1')

function Get-P4kxPhaseTestProcess([int]$ProcessId, [long]$StartTimeTicks) {
    $process = Get-Process -Id $ProcessId -ErrorAction SilentlyContinue
    if ($null -eq $process) { return }
    $sameProcess = $false
    try {
        $sameProcess = -not $process.HasExited -and $process.StartTime.ToUniversalTime().Ticks -eq $StartTimeTicks
        if ($sameProcess) { return $process }
    } finally {
        if (-not $sameProcess) { $process.Dispose() }
    }
}

function Stop-P4kxPhaseTestWorker([string]$Case) {
    $worker = $null
    try {
        try {
            $path = Join-Path $Case 'process.json'
            if ([IO.File]::Exists($path)) {
                $receipt = Get-Content -LiteralPath $path -Raw | ConvertFrom-Json -AsHashtable
                $worker = Get-P4kxPhaseTestProcess $receipt.worker_pid $receipt.worker_ticks
            }
        } finally { [IO.File]::WriteAllText((Join-Path $Case 'release'),'release') }
        if ($null -eq $worker -or $worker.WaitForExit(2000)) { return }
        try { $worker.Kill($false) }
        catch [InvalidOperationException], [ComponentModel.Win32Exception] {
            if (-not $worker.HasExited) { throw }
        }
        if (-not $worker.WaitForExit(1000)) { throw 'Owned harmless Finish worker survived cleanup.' }
    } finally {
        if ($worker) { $worker.Dispose() }
    }
}

$cases = @(
    @{mode='return'; phase='launch'; allowance=7000; error=$null},
    @{mode='hold'; phase='sample'; allowance=5000; error='Original MSI Finish sample exceeded its local allowance.'},
    @{mode='fail'; phase='collect'; allowance=7000; error='Original MSI Finish collect failed with exit code 7.'}
)
foreach ($spec in $cases) {
    $case = Join-Path $Directory $spec.mode
    $null = New-Item -ItemType Directory -Path $case
    $phaseArguments = @('-Directory',('"' + $case + '"'),'-Mode',$spec.mode)
    try {
        $failure = $null
        try {
            Invoke-P4kxMsiFinishPhase -EntryPoint $PSCommandPath -Arguments $phaseArguments -Directory $case -Phase $spec.phase -Milliseconds $spec.allowance
        } catch { $failure = $_.Exception.Message }
        if ($failure -cne $spec.error) { throw "Unexpected harmless Finish $($spec.mode) result ('$failure')." }
        if ($spec.mode -cne 'fail') {
            $proof = Get-Content -LiteralPath (Join-Path $case 'process.json') -Raw | ConvertFrom-Json -AsHashtable
            $caller = Get-P4kxPhaseTestProcess $proof.caller_pid $proof.caller_ticks
            $worker = Get-P4kxPhaseTestProcess $proof.worker_pid $proof.worker_ticks
            try {
                if ($null -ne $caller -or $null -eq $worker) {
                    throw 'Harmless Finish must release its caller and leave the caller''s detached worker alive.'
                }
            } finally {
                if ($caller) { $caller.Dispose() }
                if ($worker) { $worker.Dispose() }
            }
        }
        foreach ($stream in 'stdout','stderr') {
            $line = Get-Content -LiteralPath (Join-Path $case "same-step/$($spec.phase)-$stream.log") -Raw
            if ($line.TrimEnd() -cne "Harmless phase $($spec.mode) $stream.") {
                throw "Harmless Finish $($spec.phase) did not retain its own $stream in the expected file."
            }
        }
    } finally { Stop-P4kxPhaseTestWorker $case }
}
Write-Host 'Harmless Finish caller ownership, timeout, exit code and file output verified.'
