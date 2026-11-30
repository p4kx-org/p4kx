param(
    [Parameter(Mandatory)][string]$Directory,
    [Parameter(Mandatory)][string]$CollectionCutoffUtc,
    [Parameter(Mandatory)][string]$LaunchDigest
)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'msi-observer-finish-control.ps1')
. (Join-Path $PSScriptRoot 'msi-native-progress-liveness.ps1')

$context = Get-P4kxMsiFinishContext $Directory
$cutoff = ConvertFrom-P4kxMsiBudgetTimestamp $CollectionCutoffUtc
if ($context.request.mode -cne 'Lifecycle' -or $cutoff -ne $context.collection_cutoff -or
    [DateTimeOffset]::UtcNow -ge $cutoff -or $LaunchDigest -cnotmatch '\A[0-9a-f]{64}\z') {
    throw 'A live checkpoint requires the original Lifecycle launch before the original cutoff.'
}

$launch = Read-P4kxMsiFinishLaunch $context -ExpectedDigest $LaunchDigest
$observerDeadline = ConvertFrom-P4kxMsiBudgetTimestamp $context.request.observer_deadline_utc
$budgetMilliseconds = 15000
$sampleClock = [Diagnostics.Stopwatch]::StartNew()
$sequence = 4
$firstPath = Join-Path $context.root ('launch-sample-' + [guid]::NewGuid().ToString('N') + '.jsonl')
try {
    $started = [DateTimeOffset]::UtcNow
    $earlyParent = $null
    $earlyParentFailure = $null
    try { $earlyParent = Get-P4kxMsiObserverParentState $context.request $context.handle }
    catch { $earlyParentFailure = $_.Exception.GetType().FullName }
    $earlySupervisor = Get-P4kxMsiObservedProcess $launch.supervisor_pid $launch.supervisor_started_utc_ticks
    $journalPath = Join-Path $context.request.output_directory 'diagnostics/phase-journal.jsonl'
    $copied = Copy-P4kxMsiObserverFile $journalPath $firstPath 1MB
    $early = Read-P4kxMsiFinishJournalSample $firstPath $context.request.target $copied
    $waitFailure = $null
    try {
        if ($context.request.target -ceq 'x86_64-pc-windows-msvc') {
            $remaining = Get-P4kxMsiFinishProbeMilliseconds $observerDeadline $sampleClock $budgetMilliseconds
            if ($earlyParent -and $remaining -gt 0) {
                $parameters = @{
                    Request=$context.request;Handle=$context.handle;ParentState=$earlyParent
                    ProgressDirectory=$context.directory;Phase='lifecycle/historical-uninstall';MaximumMilliseconds=$remaining
                }
                $null = Wait-P4kxMsiOriginalBoundary @parameters
            }
        } else {
            $resultPath = Join-Path $context.directory 'result.json'
            $null = Wait-P4kxMsiFinishReceiptFile $resultPath $observerDeadline $sampleClock $budgetMilliseconds
        }
    } catch { $waitFailure = $_.Exception.GetType().FullName }

    $observed = [DateTimeOffset]::UtcNow
    $processes = @{
        supervisor=(Get-P4kxMsiObservedProcess $launch.supervisor_pid $launch.supervisor_started_utc_ticks)
    }
    $parent = Get-P4kxMsiObserverParentState $context.request $context.handle
    $checkpoint = Save-P4kxMsiObserverCheckpoint $context.request $context.handle $sequence $parent
    $secondPath = Join-Path $checkpoint 'phase-journal.jsonl'
    $saved = Read-P4kxDetachedReceipt (Join-Path $checkpoint 'checkpoint.json')
    $late = Read-P4kxMsiFinishJournalSample $secondPath $context.request.target $saved.files['phase-journal.jsonl']
    $samples = @{
        budget_ms=$budgetMilliseconds;wait_failure_type=$waitFailure
        journal_change=(Get-P4kxMsiFinishJournalChange $early $late $secondPath)
        early=@{observed_utc=$started.ToString('o');parent_state=$earlyParent.state;parent_failure_type=$earlyParentFailure;
            supervisor=$earlySupervisor;journal=$early}
        late=@{observed_utc=$observed.ToString('o');parent_state=$parent.state;supervisor=$processes.supervisor;journal=$late;
            original_diagnostic_result=$saved.files['original-diagnostic-result.json']}
    }
} finally {
    [IO.File]::Delete($firstPath)
}

$historicalProbe = $null
if ($context.request.target -ceq 'x86_64-pc-windows-msvc') {
    $historicalProbe = @{ budget_ms=$budgetMilliseconds;started_utc=$started.ToString('o');finished_utc=$observed.ToString('o') }
    if ($waitFailure) { $historicalProbe.wait_failure_type = $waitFailure }
    try {
        $boundary = Read-P4kxMsiOriginalBoundary $secondPath $context.request.target 'lifecycle/historical-uninstall'
        $historicalProbe.journal_present = $boundary.journal.present
        $historicalProbe.transaction = $boundary.historical_uninstall.transaction
        $historicalProbe.client_wait = $boundary.historical_uninstall.client_wait
    } catch { $historicalProbe.journal_failure_type = $_.Exception.GetType().FullName }
}
$files = @{}
foreach ($name in @('result.json','wait-result.json')) {
    $files[$name] = Copy-P4kxMsiObserverFile (Join-Path $context.directory $name) (Join-Path $checkpoint "finish-$name") 16KB
}
$runner = @{}
$runnerVariables = @{ image_os='ImageOS';image_version='ImageVersion';runner_version='RUNNER_VERSION' }
foreach ($key in $runnerVariables.Keys) {
    $value = [Environment]::GetEnvironmentVariable($runnerVariables[$key])
    if ($value -cmatch '\A[A-Za-z0-9._-]{1,80}\z') { $runner[$key] = $value }
}
if ([DateTimeOffset]::UtcNow -ge $cutoff) { throw 'The live checkpoint reached the original collection cutoff.' }
$proof = @{
    schema=1;role='native-msi-finish-launch-checkpoint';revision=$context.request.revision
    run=$context.request.run;attempt=$context.request.attempt;target=$context.request.target
    sequence=$sequence;request_sha256=$context.digest;launch_sha256=$LaunchDigest
    checkpoint_sha256=(Get-P4kxDetachedReceiptDigest (Join-Path $checkpoint 'checkpoint.json'))
    observed_utc=$observed.ToString('o');collection_cutoff_utc=$cutoff.ToString('o')
    processes=$processes;files=$files;runner=$runner;samples=$samples
    completed_success=$false;native_completion_unproven=$true;mutation_authority=$false
}
if ($historicalProbe) { $proof.historical_uninstall = $historicalProbe }
Write-P4kxDetachedReceipt (Join-Path $checkpoint 'post-launch.json') $proof
