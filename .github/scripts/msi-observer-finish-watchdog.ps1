$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'msi-diagnostic-budget.ps1')
. (Join-Path $PSScriptRoot 'msi-observer-finish-receipt-poll.ps1')

function Invoke-P4kxMsiHostedFinishWatchdog {
    param(
        [Parameter(Mandatory)][string]$Directory,
        [Parameter(Mandatory)][string]$CollectionCutoffUtc,
        [string]$WorkerScript = (Join-Path $PSScriptRoot 'msi-observer-finish-hosted-worker.ps1'),
        [long]$MonitorStartedUtcTicks,
        [string]$LaunchDigest,
        [ValidateRange(1,10000)][int]$ProgressIntervalMilliseconds = 10000
    )
    $cutoff = ConvertFrom-P4kxMsiBudgetTimestamp $CollectionCutoffUtc
    $timer = [Diagnostics.Stopwatch]::StartNew()
    $budget = Get-P4kxMsiRemainingBudget $CollectionCutoffUtc
    $privateLogs = [IO.Path]::Combine($Directory, 'finish-supervision')
    $start = @{
        FilePath = [Environment]::ProcessPath
        ArgumentList = @('-NoLogo','-NoProfile','-NonInteractive','-File',('"' + $WorkerScript + '"'),
            '-Directory',('"' + $Directory + '"'),'-CollectionCutoffUtc',$CollectionCutoffUtc)
        WindowStyle = 'Hidden'
        PassThru = $true
        RedirectStandardOutput = [IO.Path]::Combine($privateLogs, 'host-stdout.log')
        RedirectStandardError = [IO.Path]::Combine($privateLogs, 'host-stderr.log')
    }
    if ($PSBoundParameters.ContainsKey('LaunchDigest')) {
        if ($LaunchDigest -cnotmatch '\A[0-9a-f]{64}\z') { throw 'Hosted Finish requires the original launch digest.' }
        $start.ArgumentList += @('-LaunchDigest',$LaunchDigest)
    }
    if ($MonitorStartedUtcTicks -gt 0) {
        $start.ArgumentList += @('-MonitorPid',$PID,'-MonitorStartedUtcTicks',$MonitorStartedUtcTicks)
    }
    $hosted = $MonitorStartedUtcTicks -eq 0 -and $env:GITHUB_ACTIONS -ceq 'true' -and $env:RUNNER_ENVIRONMENT -ceq 'github-hosted'
    if ($hosted) { Write-Host '::notice title=Native MSI Finish watchdog::Starting the bound receipt observer. Native completion is unproven.' }
    $owned = Start-Process @start
    try {
        if ($hosted) { Write-Host "P4KX MSI Finish watchdog: state=started pid=$($owned.Id)" }
        $exited = $false
        do {
            $remaining = Get-P4kxMsiFinishProbeMilliseconds $cutoff $timer $budget
            if ($remaining -eq 0) { break }
            $exited = $owned.WaitForExit([Math]::Min($remaining, $ProgressIntervalMilliseconds))
            if ($hosted -and -not $exited -and $remaining -gt $ProgressIntervalMilliseconds) {
                $elapsed = $timer.ElapsedMilliseconds
                $left = Get-P4kxMsiFinishProbeMilliseconds $cutoff $timer $budget
                Write-Host "P4KX MSI Finish watchdog: state=running pid=$($owned.Id) elapsed_ms=$elapsed remaining_ms=$left"
            }
        } until ($exited)
        if (-not $exited -or [DateTimeOffset]::UtcNow -gt $cutoff -or $timer.Elapsed.TotalMilliseconds -gt $budget) {
            if ($hosted) { Write-Host '::notice title=Native MSI Finish watchdog::The receipt observer reached its original deadline. Native completion is unproven.' }
            $failureSettlementMilliseconds = 750
            [void]$owned.WaitForExit($failureSettlementMilliseconds)
            throw 'Hosted Finish observation exceeded its original collection deadline.'
        }
        $code = $owned.ExitCode
        if ($hosted) { Write-Host "::notice title=Native MSI Finish watchdog::Receipt observer exited $code. Native completion is unproven." }
        return $code
    } finally {
        try {
            if (-not $owned.HasExited) {
                if ($hosted) { Write-Host "P4KX MSI Finish watchdog: state=terminating pid=$($owned.Id)" }
                try { $owned.Kill($false) }
                catch [InvalidOperationException], [ComponentModel.Win32Exception] {
                    if (-not $owned.HasExited) { throw }
                }
                if (-not $owned.WaitForExit(1000)) { throw 'The owned hosted Finish observer did not stop after its watchdog.' }
            }
        } finally { $owned.Dispose() }
    }
}

function Invoke-P4kxMsiBoundFinishWait {
    param(
        [Parameter(Mandatory)][string]$Directory,
        [Parameter(Mandatory)][string]$CollectionCutoffUtc,
        [Parameter(Mandatory)][string]$LaunchDigest
    )
    $code = Invoke-P4kxMsiHostedFinishWatchdog -Directory $Directory -CollectionCutoffUtc $CollectionCutoffUtc -LaunchDigest $LaunchDigest
    if ($code -ne 0) { throw "Hosted Finish bound receipt observer failed with exit code $code." }
}
