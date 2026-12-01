# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

function New-P4kxWindowsReleaseBuildEvidence {
    param(
        [ValidateSet('x86_64-pc-windows-msvc','aarch64-pc-windows-msvc')][string] $Target,
        [ValidatePattern('^[0-9a-f]{40}$')][string] $Revision,
        [ValidatePattern('^[1-9][0-9]*$')][string] $RunId,
        [ValidatePattern('^[1-9][0-9]*$')][string] $Attempt,
        [DateTimeOffset] $DeadlineUtc
    )
    $elapsedBudget = $DeadlineUtc - [DateTimeOffset]::UtcNow
    if ($elapsedBudget.TotalMilliseconds -le 0 -or $elapsedBudget.TotalMinutes -gt 90) {
        throw 'Invalid Windows release build deadline.'
    }
    [ordered]@{
        schema = 1
        role = 'windows-release-application-build'
        revision = $Revision
        run = $RunId
        attempt = $Attempt
        target = $Target
        deadline_utc = $DeadlineUtc.ToUniversalTime().ToString('o')
    }
}

function Write-P4kxWindowsReleaseBuildEvent {
    param(
        [System.Collections.IDictionary] $Evidence,
        [string] $Path,
        [ValidateSet('admitted','starting','running','terminating','succeeded','failed','timeout','watchdog_error','cleanup_error')]
        [string] $State,
        [long] $ElapsedMilliseconds,
        [Nullable[int]] $ProcessId,
        [Nullable[int]] $ExitCode
    )
    $event = $Evidence + [ordered]@{
        state = $State
        at_utc = [DateTimeOffset]::UtcNow.ToString('o')
        elapsed_ms = $ElapsedMilliseconds
        pid = $ProcessId
        exit_code = $ExitCode
    }
    $json = ConvertTo-Json -InputObject $event -Compress
    try { [IO.File]::AppendAllText($Path, $json + [Environment]::NewLine) }
    catch { Write-Warning "Windows release build diagnostic write failed ($($_.Exception.GetType().Name))." }
    Write-Host "P4KX Windows release build: target=$($Evidence.target) state=$State elapsed_ms=$ElapsedMilliseconds pid=$ProcessId exit_code=$ExitCode"
}

function Stop-P4kxWindowsReleaseBuildProcess([Diagnostics.Process] $Process) {
    if ($Process.HasExited) { return }
    try { $Process.Kill($true) }
    catch [InvalidOperationException], [ComponentModel.Win32Exception] {
        if (-not $Process.HasExited) { throw }
    }
    if (-not $Process.WaitForExit(5000)) { throw 'The Windows release build process did not stop after termination.' }
}

function Invoke-P4kxWindowsReleaseBuild {
    param(
        [string] $Executable,
        [string[]] $Arguments,
        [string] $WorkingDirectory,
        [string] $EvidenceDirectory,
        [System.Collections.IDictionary] $Evidence,
        [ValidateRange(100,30000)][int] $ProgressMilliseconds = 15000
    )
    $progressPath = Join-Path $EvidenceDirectory 'progress.jsonl'
    if ([IO.File]::Exists($progressPath)) { throw 'Windows release build diagnostics must use a fresh path.' }
    $deadlineUtc = [DateTimeOffset]::Parse($Evidence.deadline_utc, [Globalization.CultureInfo]::InvariantCulture)
    $allowanceMilliseconds = [long][Math]::Max(0, ($deadlineUtc - [DateTimeOffset]::UtcNow).TotalMilliseconds)
    $timer = [Diagnostics.Stopwatch]::StartNew()
    $start = [Diagnostics.ProcessStartInfo]::new($Executable)
    $start.WorkingDirectory = $WorkingDirectory
    $start.UseShellExecute = $false
    foreach ($argument in $Arguments) { $start.ArgumentList.Add($argument) }
    $process = [Diagnostics.Process]::new()
    $process.StartInfo = $start
    $state = 'watchdog_error'
    $processId = $null
    $exitCode = $null
    try {
        Write-P4kxWindowsReleaseBuildEvent $Evidence $progressPath starting $timer.ElapsedMilliseconds $null $null
        if ($timer.ElapsedMilliseconds -ge $allowanceMilliseconds) {
            $state = 'timeout'
        } else {
            if (-not $process.Start()) { throw 'The Windows release build process did not start.' }
            $processId = $process.Id
            Write-P4kxWindowsReleaseBuildEvent $Evidence $progressPath running $timer.ElapsedMilliseconds $processId $null
            while (($remaining = $allowanceMilliseconds - $timer.ElapsedMilliseconds) -gt 0) {
                if ($process.WaitForExit([int][Math]::Min($remaining, $ProgressMilliseconds))) {
                    $exitCode = $process.ExitCode
                    $state = if ($exitCode -eq 0) { 'succeeded' } else { 'failed' }
                    break
                }
                if ($timer.ElapsedMilliseconds -lt $allowanceMilliseconds) {
                    Write-P4kxWindowsReleaseBuildEvent $Evidence $progressPath running $timer.ElapsedMilliseconds $processId $null
                }
            }
            if ($null -eq $exitCode) { $state = 'timeout' }
        }
    }
    finally {
        try {
            if ($null -ne $processId -and $null -eq $exitCode) {
                Write-P4kxWindowsReleaseBuildEvent $Evidence $progressPath terminating $timer.ElapsedMilliseconds $processId $null
                Stop-P4kxWindowsReleaseBuildProcess $process
            }
        }
        catch {
            $state = 'cleanup_error'
            throw
        }
        finally {
            $process.Dispose()
            Write-P4kxWindowsReleaseBuildEvent $Evidence $progressPath $state $timer.ElapsedMilliseconds $processId $exitCode
        }
    }
    if ($state -ceq 'timeout') { throw 'Native release build exhausted its producer deadline.' }
    if ($exitCode -ne 0) { throw "Native release build failed with exit code $exitCode." }
}
