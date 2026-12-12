param(
    [Parameter(Mandatory)][string]$Directory,
    [ValidatePattern('\A[0-9a-f]{64}\z')][string]$ExpectedRequestDigest
)
$ErrorActionPreference = 'Stop'
foreach ($name in 'GITHUB_ENV','GITHUB_OUTPUT','GITHUB_PATH','GITHUB_STATE','GITHUB_STEP_SUMMARY') {
    [Environment]::SetEnvironmentVariable($name, $null)
}
. (Join-Path $PSScriptRoot 'msi-observer-finish-control.ps1')

function Write-P4kxMsiSupervisorProgress([string]$Stage, [string]$Status, [string]$RequestDigest) {
    try {
        Write-P4kxMsiObserverProgress $Stage $Status -Directory $progressDirectory -RequestDigest $RequestDigest `
            -SupervisorStartedUtcTicks $supervisorStartedUtcTicks -FileOnly
    } catch {
        Write-Warning "Could not preserve Finish supervisor marker $Stage $Status ($($_.Exception.GetType().Name))." -WarningAction Continue
    }
}

$self = [Diagnostics.Process]::GetCurrentProcess()
try { $supervisorStartedUtcTicks = $self.StartTime.ToUniversalTime().Ticks }
finally { $self.Dispose() }
$progressDirectory = Join-Path ([IO.Path]::GetFullPath($Directory)) 'finish-supervision'
Write-P4kxMsiSupervisorProgress finishSupervisorBinding begin $ExpectedRequestDigest
$context = Get-P4kxMsiFinishContext $Directory
Write-P4kxMsiSupervisorProgress finishSupervisorBinding end $context.digest
$result = @{
    schema=1;role='native-msi-finish-supervisor-result';request_sha256=$context.digest
    supervisor_pid=$PID;supervisor_started_utc_ticks=$supervisorStartedUtcTicks
    caller_pid=$null;caller_exited=$false;caller_exit_code=$null;observed_exit_utc=$null
    caller_result_sha256=$null;timed_out=$false;mutation_authority=$false
}
$owned = $null
try {
    try {
        $null = Get-P4kxMsiSnapshotBudget $context.cutoff.ToString('o')
        Write-P4kxMsiSupervisorProgress finishSupervisorCaller begin $context.digest
        $owned = Start-P4kxMsiFinishProcess $context 'invoke-msi-observer.ps1' caller @('-Stage','Finish','-WaitMilliseconds','0')
        Write-P4kxMsiSupervisorProgress finishSupervisorCaller end $context.digest
        $result.caller_pid = $owned.Id
        $remaining = [int][Math]::Max(0,[Math]::Ceiling(($context.cutoff - [DateTimeOffset]::UtcNow).TotalMilliseconds))
        if ($owned.WaitForExit($remaining)) { $result.observed_exit_utc = [DateTimeOffset]::UtcNow.ToString('o') }
        else { $result.timed_out = $true }
    } finally {
        if ($null -ne $owned) {
            try {
                if (-not $owned.HasExited) {
                    $owned.Kill($false)
                    [void]$owned.WaitForExit(1000)
                }
                $result.caller_exited = $owned.HasExited
                if ($owned.HasExited) { $result.caller_exit_code = $owned.ExitCode }
            } finally { $owned.Dispose() }
        }
    }
    $caller = Join-Path $context.root 'snapshots/09/caller-result.json'
    if ([IO.File]::Exists($caller)) { $result.caller_result_sha256 = Get-P4kxDetachedReceiptDigest $caller }
} finally {
    Write-P4kxMsiSupervisorProgress finishSupervisorReceipt begin $context.digest
    Write-P4kxDetachedReceipt (Join-Path $context.directory 'result.json') $result
    Write-P4kxMsiSupervisorProgress finishSupervisorReceipt end $context.digest
}
