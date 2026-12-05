$ErrorActionPreference = 'Stop'

function Invoke-P4kxMsiFinishPhase {
    param(
        [Parameter(Mandatory)][string]$EntryPoint,
        [Parameter(Mandatory)][string[]]$Arguments,
        [Parameter(Mandatory)][string]$Directory,
        [Parameter(Mandatory)][ValidateSet('launch','sample','collect')][string]$Phase,
        [ValidateRange(1001,60000)][int]$Milliseconds=60000
    )
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $cleanupMilliseconds = 1000
    $logs = Join-Path $Directory 'same-step'
    [IO.Directory]::CreateDirectory($logs) | Out-Null
    $start = @{
        FilePath=[Environment]::ProcessPath
        ArgumentList=@('-NoLogo','-NoProfile','-NonInteractive','-File',('"' + $EntryPoint + '"')) + $Arguments
        WorkingDirectory=(Get-Location).ProviderPath
        WindowStyle='Hidden'
        PassThru=$true
        RedirectStandardOutput=(Join-Path $logs "$Phase-stdout.log")
        RedirectStandardError=(Join-Path $logs "$Phase-stderr.log")
    }
    $process = Start-Process @start
    try {
        $remaining = [int][Math]::Max(0, $Milliseconds - $cleanupMilliseconds - $clock.ElapsedMilliseconds)
        if ($remaining -eq 0 -or -not $process.WaitForExit($remaining)) {
            throw "Original MSI Finish $Phase exceeded its local allowance."
        }
        if ($process.ExitCode -ne 0) {
            throw "Original MSI Finish $Phase failed with exit code $($process.ExitCode)."
        }
    } finally {
        try {
            if (-not $process.HasExited) {
                try { $process.Kill($false) }
                catch [InvalidOperationException], [ComponentModel.Win32Exception] {
                    if (-not $process.HasExited) { throw }
                }
                if (-not $process.WaitForExit($cleanupMilliseconds)) {
                    throw "The owned MSI Finish $Phase caller did not terminate after its watchdog."
                }
            }
        } finally { $process.Dispose() }
    }
}
