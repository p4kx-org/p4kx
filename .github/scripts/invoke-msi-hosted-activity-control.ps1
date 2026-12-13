param(
    [Parameter(Mandatory)][ValidateSet('Prepare','Wait','Capture','Verify')][string]$Stage,
    [Parameter(Mandatory)][string]$Directory
)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'windows-msi-summary.ps1')
. (Join-Path $PSScriptRoot 'msi-observer-finish-control.ps1')
. (Join-Path $PSScriptRoot 'msi-observer-finish-stamps.ps1')
. (Join-Path $PSScriptRoot 'msi-observer-finish-watchdog.ps1')

function New-P4kxHostedActivityFixture([string]$Root, $Identity, [string]$Tracking) {
    $observer = Join-Path $Root 'installer-check/observer'
    $diagnostics = Join-Path $Root 'installer-check/diagnostics'
    $finish = Join-Path $observer 'finish-supervision'
    foreach ($path in $finish,$diagnostics) { [void][IO.Directory]::CreateDirectory($path) }

    $process = Get-Process -Id $PID
    try { $started = [DateTimeOffset]$process.StartTime.ToUniversalTime() } finally { $process.Dispose() }
    $deadline = $started.AddSeconds(119).ToString('o')
    $env:P4KX_MSI_DIAGNOSTIC_DEADLINE_UTC = $deadline
    $budget = New-P4kxMsiStepBudget $deadline $started
    $observerDeadline = $started.AddMinutes($budget.minutes)
    $workerDigest = Get-P4kxDetachedDigest (Join-Path $PSScriptRoot 'check-msi.ps1')
    $requestPath = Join-Path $observer 'request.json'
    $invocation = Join-Path $Root 'no-install-invocation.json'
    $output = Join-Path $Root 'installer-check'
    Write-P4kxDetachedReceipt $invocation @{Target=$Identity.target;OutputDirectory=$output}
    $unproven = @{schema=1;completed_success=$false;native_completion_unproven=$true;mutation_authority=$false}
    $request = $Identity + $unproven + @{
        role='native-msi-observer-request';mode='Lifecycle';purpose='synthetic-hosted-relay-control'
        prepared_at_utc=$started.ToString('o');deadline_utc=$deadline;observer_deadline_utc=$observerDeadline.ToString('o')
        observer_budget_ms=$budget.minutes*60000;step_minutes=[string]$budget.minutes;step_computed_at_utc=$budget.computed_at_utc
        tracking_sha256=$Tracking;script='check-msi.ps1';script_sha256=$workerDigest;sources=@(Get-P4kxMsiObserverSources)
        directory=$observer;invocation=$invocation;invocation_sha256=(Get-P4kxDetachedDigest $invocation)
        output_directory=$output;location=(Get-Location).ProviderPath;native_directory=[IO.Directory]::GetCurrentDirectory()
    }
    Assert-P4kxMsiObserverBinding $request $observer
    Write-P4kxDetachedReceipt $requestPath $request
    $requestDigest = Get-P4kxDetachedReceiptDigest $requestPath
    $processIdentity = @{pid=$PID;started_utc_ticks=$started.UtcTicks;request_sha256=$requestDigest}
    Write-P4kxDetachedReceipt (Join-Path $observer 'handle.json') ($processIdentity + @{
        schema=1;role='native-msi-observer-handle'
    })
    Write-P4kxDetachedReceipt (Join-Path $observer 'parent-start.json') ($processIdentity + $unproven + @{
        role='native-msi-observer-parent-start';mode='Lifecycle';tracking_sha256=$Tracking
    })
    Write-P4kxDetachedReceipt (Join-Path $diagnostics 'diagnostic-start.json') ($Identity + $unproven + @{
        role='native-msi-diagnostic-start';parent_pid=$PID;worker_script='check-msi.ps1';worker_sha256=$workerDigest
        process_arch=[Runtime.InteropServices.RuntimeInformation]::ProcessArchitecture.ToString()
        deadline_utc=$deadline;worker_deadline_utc=$observerDeadline.ToString('o');budget_ms=$budget.minutes*60000
    })
    $context = New-P4kxMsiPhaseContext $diagnostics $Identity.target
    $null = Start-P4kxMsiPhase $context 'worker'
    $phase = Start-P4kxMsiPhase $context 'lifecycle/repair'
    Stop-P4kxMsiPhase $context $phase
    $phase = Start-P4kxMsiPhase $context 'runtime/repaired'
    Stop-P4kxMsiPhase $context $phase

    $cutoff = Get-P4kxMsiFinishCutoff $request
    $collection = $cutoff.AddSeconds(3)
    if ($collection -gt (ConvertFrom-P4kxMsiBudgetTimestamp $deadline)) {
        throw 'The harmless Finish collection window exceeds its original diagnostic deadline.'
    }
    $launchPath = Join-Path $finish 'launch.json'
    Write-P4kxDetachedReceipt $launchPath @{
        schema=1;role='native-msi-finish-supervisor-launch';request_sha256=$requestDigest
        supervisor_pid=$PID;supervisor_started_utc_ticks=$started.UtcTicks;cutoff_utc=$cutoff.ToString('o')
        collection_cutoff_utc=$collection.ToString('o');mutation_authority=$false
    }
    return $Identity + @{
        deadline_utc=$deadline;collection_cutoff_utc=$collection.ToString('o')
        request_sha256=$requestDigest;launch_sha256=(Get-P4kxDetachedReceiptDigest $launchPath)
        journal_sha256=(Get-P4kxDetachedDigest $context.journal);journal=(Read-P4kxMsiPhaseJournal $context.journal)
    }
}

function Assert-P4kxHostedActivityAbsent($Context) {
    foreach ($path in (Join-Path $Context.directory 'result.json'),(Join-Path $Context.root 'observer-result.json')) {
        if ([IO.Path]::Exists($path)) { throw 'The harmless Finish control must have no original terminal result.' }
    }
}

function Invoke-P4kxHostedActivityWait([string]$Observer, $Fixture, $Identity, [string]$ReceiptPath) {
    $context = Get-P4kxMsiFinishContext $Observer
    $launch = Read-P4kxMsiFinishLaunch $context -ExpectedDigest $Fixture.launch_sha256
    if ($context.digest -cne $Fixture.request_sha256 -or $context.request.purpose -cne 'synthetic-hosted-relay-control' -or
        $context.collection_cutoff.ToString('o') -cne $Fixture.collection_cutoff_utc) {
        throw 'The harmless Finish wait differs from its original fixture.'
    }
    Assert-P4kxHostedActivityAbsent $context
    $stamps = Open-P4kxMsiFinishStamps $Observer
    $stamps.launch_sha256 = $Fixture.launch_sha256
    $stamps.collection_cutoff_utc = $Fixture.collection_cutoff_utc
    $started = [DateTimeOffset]::UtcNow
    $failure = $null
    $outcome = 'error'
    Write-P4kxMsiFinishStamp $stamps 6 wait enter
    try {
        Invoke-P4kxMsiBoundFinishWait -Directory $Observer -CollectionCutoffUtc $Fixture.collection_cutoff_utc -LaunchDigest $Fixture.launch_sha256
        $outcome = 'return'
    } catch { $failure = $_.Exception.Message }
    finally { Write-P4kxMsiFinishStamp $stamps 7 wait $outcome }
    $finished = [DateTimeOffset]::UtcNow
    $cutoff = $context.collection_cutoff
    if ($failure -cnotin @('Hosted Finish observation exceeded its original collection deadline.',
            'Hosted Finish bound receipt observer failed with exit code 1.') -or
        $finished -lt $cutoff.AddMilliseconds(-1) -or $finished -gt $cutoff.AddSeconds(3)) {
        throw 'Hosted Finish did not return a bounded refusal of the absent result.'
    }
    Assert-P4kxHostedActivityAbsent $context
    $waitPath = Join-Path $context.directory 'wait-result.json'
    $wait = Read-P4kxDetachedReceipt $waitPath
    $observed = ConvertFrom-P4kxMsiBudgetTimestamp $wait.observed_utc
    if ($wait.schema -ne 1 -or $wait.role -cne 'native-msi-finish-receipt-wait' -or
        $wait.request_sha256 -cne $Fixture.request_sha256 -or $wait.launch_sha256 -cne $Fixture.launch_sha256 -or
        $wait.supervisor_pid -ne $launch.supervisor_pid -or $wait.supervisor_started_utc_ticks -ne $launch.supervisor_started_utc_ticks -or
        $wait.deadline_utc -cne $Fixture.collection_cutoff_utc -or !$wait.Contains('result_sha256') -or $null -ne $wait.result_sha256 -or
        $wait.mutation_authority -ne $false -or $observed -lt $cutoff.AddMilliseconds(-1) -or $observed -gt $finished) {
        throw 'Hosted Finish refusal lacks the original bound negative Wait receipt.'
    }
    Write-P4kxDetachedReceipt $ReceiptPath ($Identity + @{
        schema=1;role='synthetic-native-msi-relay-wait';started_utc=$started.ToString('o');finished_utc=$finished.ToString('o')
        collection_cutoff_utc=$Fixture.collection_cutoff_utc;request_sha256=$Fixture.request_sha256
        launch_sha256=$Fixture.launch_sha256;wait_receipt_sha256=(Get-P4kxDetachedReceiptDigest $waitPath)
        completed_success=$false;native_completion_unproven=$true;mutation_authority=$false
    })
}

function Read-P4kxHostedActivityProbe([string]$Root, $Fixture, $Wait) {
    $probe = [ordered]@{}
    $prefix = "windows-msi-finish-relay-$($Fixture.run)-$($Fixture.attempt)-$($Fixture.target)-worker-"
    foreach ($status in 'begin','end') {
        $leaf = "finishWaitFirstProbe-$status.json"
        $local = Join-Path $Root "installer-check/observer/finish-supervision/$leaf"
        $remoteName = $prefix + $leaf
        $remote = Join-Path $Root "downloaded-finish/$remoteName"
        $staged = Join-Path $Root "finish-relay/stamps/$remoteName"
        $raw = Read-P4kxDetachedReceipt $local
        $published = Read-P4kxDetachedReceipt $remote
        $observed = ConvertFrom-P4kxMsiBudgetTimestamp $raw.observed_utc
        if ($raw.schema -ne 1 -or $raw.role -cne 'native-msi-observer-progress' -or
            $raw.stage -cne 'finishWaitFirstProbe' -or $raw.status -cne $status -or
            $raw.revision -cne $Fixture.revision -or $raw.run -cne $Fixture.run -or
            $raw.attempt -cne $Fixture.attempt -or $raw.target -cne $Fixture.target -or
            $raw.request_sha256 -cne $Fixture.request_sha256 -or $raw.launch_sha256 -cne $Fixture.launch_sha256 -or
            $raw.binding_unproven -ne $true -or $raw.completed_success -ne $false -or $raw.native_completion_unproven -ne $true -or $raw.mutation_authority -ne $false -or
            $observed -lt $Wait.started_utc -or $observed -gt $Wait.finished_utc -or $published.Count -ne $raw.Count) {
            throw 'The first Finish probe marker lacks its original identity, phase or time.'
        }
        foreach ($name in $raw.Keys) {
            if (!$published.Contains($name) -or $published[$name] -cne $raw[$name]) {
                throw 'The downloaded first Finish probe differs from its original marker.'
            }
        }
        $digest = Get-P4kxDetachedReceiptDigest $remote
        if ($digest -cne (Get-P4kxDetachedReceiptDigest $staged)) {
            throw 'The downloaded first Finish probe differs from the original staged relay bytes.'
        }
        $probe[$status] = @{observed_utc=$raw.observed_utc;original_sha256=(Get-P4kxDetachedReceiptDigest $local);published_sha256=$digest}
    }
    if ((ConvertFrom-P4kxMsiBudgetTimestamp $probe.end.observed_utc) -lt
        (ConvertFrom-P4kxMsiBudgetTimestamp $probe.begin.observed_utc)) {
        throw 'The first Finish probe end precedes its original begin.'
    }
    return $probe
}

function Test-P4kxHostedActivityHeartbeat($Record, $Fixture, $Wait) {
    if ($Record.schema -ne 1 -or $Record.role -cne 'native-msi-lifecycle-diagnostic' -or
        $Record.revision -cne $Fixture.revision -or $Record.run -cne $Fixture.run -or
        $Record.attempt -cne $Fixture.attempt -or $Record.target -cne $Fixture.target -or
        !(Test-P4kxMsiSummaryNumber $Record.sequence 224 1) -or
        $Record.reason -cne 'heartbeat' -or $Record.request_status -cne 'bound' -or
        $Record.request_sha256 -cne $Fixture.request_sha256 -or $Record.activity_status -cne 'observed' -or
        $Record.diagnostic_only -ne $true -or $Record.native_completion_unproven -ne $true -or
        $Record.mutation_authority -ne $false -or $Record.terminal_observed -ne $false) { return $false }
    $stamp = ConvertFrom-P4kxMsiSummaryUtc $Record.observed_utc
    if ($null -eq $stamp -or $stamp -lt $Wait.started_utc -or $stamp -gt $Wait.finished_utc) { return $false }
    $journal = $Record.activity.journal
    if ($journal.status -cne 'observed' -or $journal.events -ne $Fixture.journal.events -or
        $journal.active.Count -ne 1 -or $journal.active[0] -cne 'worker' -or
        $null -ne $journal.terminal -or $journal.trailing_incomplete -ne $false) { return $false }
    foreach ($name in $Fixture.journal.last_event.Keys) {
        if ($journal.last_event[$name] -cne $Fixture.journal.last_event[$name]) { return $false }
    }
    return $true
}

if (!$IsWindows -or $env:GITHUB_ACTIONS -cne 'true' -or $env:RUNNER_ENVIRONMENT -cne 'github-hosted' -or
    $env:GITHUB_SHA -cnotmatch '\A[0-9a-f]{40}\z' -or $env:GITHUB_RUN_ID -cnotmatch '\A[1-9][0-9]*\z' -or
    $env:GITHUB_RUN_ATTEMPT -cnotmatch '\A[1-9][0-9]*\z') {
    throw 'Hosted Finish control requires a native Windows Actions job.'
}
$identity = @{revision=$env:GITHUB_SHA;run=$env:GITHUB_RUN_ID;attempt=$env:GITHUB_RUN_ATTEMPT;target=$env:P4KX_TARGET}
Assert-P4kxNativeHost (Get-P4kxPlatform -Target $identity.target)
$tracking = Get-P4kxDetachedTrackingDigest
if (!$tracking) { throw 'The hosted tracking identity is absent.' }
$root = [IO.Path]::GetFullPath($Directory)
$observer = Join-Path $root 'installer-check/observer'
$evidence = Join-Path $root 'control-evidence'
$fixturePath = Join-Path $root 'fixture.json'
$waitPath = Join-Path $evidence 'wait.json'

switch ($Stage) {
    'Prepare' {
        if ([IO.Path]::Exists($evidence) -or [IO.Path]::Exists($observer) -or
            ![IO.File]::Exists((Join-Path $root 'finish-relay/relay.mjs'))) {
            throw 'Hosted Finish control requires a fresh fixture with staged relay code.'
        }
        [void][IO.Directory]::CreateDirectory($evidence)
        $fixture = New-P4kxHostedActivityFixture $root $identity $tracking
        Write-P4kxDetachedReceipt $fixturePath $fixture
        "P4KX_RELAY_CONTROL_DEADLINE_UTC=$($fixture.deadline_utc)" >> $env:GITHUB_ENV
    }
    'Wait' {
        $fixture = Read-P4kxDetachedReceipt $fixturePath
        Invoke-P4kxHostedActivityWait $observer $fixture $identity $waitPath
    }
    'Capture' {
        $capture = $identity + @{schema=1;role='synthetic-native-msi-relay-capture';status='missing';relay_status=$null;
            diagnostic_only=$true;native_completion_unproven=$true;mutation_authority=$false}
        $statusPath = Join-Path $root 'finish-relay/relay-status.json'
        if ([IO.File]::Exists($statusPath)) {
            try {
                $fixture = Read-P4kxDetachedReceipt $fixturePath
                $record = Read-P4kxMsiRelayStatus $statusPath $fixture
                if ($null -eq $record) { $capture.status = 'unreadable' }
                else { $capture.status = 'observed'; $capture.relay_status = $record }
            } catch { $capture.status = 'unreadable' }
        }
        Write-P4kxDetachedReceipt (Join-Path $evidence 'local-status.json') $capture
    }
    'Verify' {
        $fixture = Read-P4kxDetachedReceipt $fixturePath
        $wait = Read-P4kxDetachedReceipt $waitPath
        foreach ($name in $identity.Keys) {
            if ($fixture[$name] -cne $identity[$name] -or $wait[$name] -cne $identity[$name]) {
                throw 'Hosted Finish fixture or Wait run identity differs.'
            }
        }
        $wait.started_utc = ConvertFrom-P4kxMsiBudgetTimestamp $wait.started_utc
        $wait.finished_utc = ConvertFrom-P4kxMsiBudgetTimestamp $wait.finished_utc
        if ($wait.schema -ne 1 -or $wait.role -cne 'synthetic-native-msi-relay-wait' -or
            $wait.request_sha256 -cne $fixture.request_sha256 -or $wait.launch_sha256 -cne $fixture.launch_sha256 -or
            $wait.collection_cutoff_utc -cne $fixture.collection_cutoff_utc -or $wait.finished_utc -le $wait.started_utc.AddSeconds(60) -or
            $wait.completed_success -ne $false -or $wait.native_completion_unproven -ne $true -or $wait.mutation_authority -ne $false) {
            throw 'The hosted Finish wait did not span a complete relay heartbeat interval.'
        }
        $request = Join-Path $observer 'request.json'
        $journal = Join-Path $root 'installer-check/diagnostics/phase-journal.jsonl'
        $launch = Join-Path $observer 'finish-supervision/launch.json'
        $waitReceipt = Join-Path $observer 'finish-supervision/wait-result.json'
        if ((Get-P4kxDetachedReceiptDigest $request) -cne $fixture.request_sha256 -or
            (Get-P4kxDetachedDigest $journal) -cne $fixture.journal_sha256 -or
            (Get-P4kxDetachedReceiptDigest $launch) -cne $fixture.launch_sha256 -or
            (Get-P4kxDetachedReceiptDigest $waitReceipt) -cne $wait.wait_receipt_sha256) {
            throw 'Hosted Finish request, launch, negative receipt or frozen journal changed.'
        }
        $probe = Read-P4kxHostedActivityProbe $root $fixture $wait
        $firstProbeEnd = ConvertFrom-P4kxMsiBudgetTimestamp $probe.end.observed_utc
        $remote = Join-Path $root 'downloaded-activity'
        $prefix = "windows-msi-activity-$($identity.run)-$($identity.attempt)-$($identity.target)-"
        foreach ($file in Get-ChildItem -LiteralPath $remote -Filter '*.json' -File) {
            if ($file.Name -cnotmatch ('\A' + [regex]::Escape($prefix) + '[0-9]{3}\.json\z')) { continue }
            $record = Read-P4kxDetachedReceipt $file.FullName
            if (!(Test-P4kxHostedActivityHeartbeat $record $fixture $wait)) { continue }
            if ((ConvertFrom-P4kxMsiSummaryUtc $record.observed_utc) -lt $firstProbeEnd -or
                $file.Name -cne ('{0}{1:d3}.json' -f $prefix,[int]$record.sequence)) { continue }
            $local = Join-Path (Join-Path $root 'finish-relay/activity') $file.Name
            $digest = Get-P4kxDetachedReceiptDigest $file.FullName
            if ($digest -cne (Get-P4kxDetachedReceiptDigest $local)) { throw 'The downloaded heartbeat differs from the original staged bytes.' }
            Write-P4kxDetachedReceipt (Join-Path $evidence 'result.json') ($identity + @{
                schema=1;role='synthetic-native-msi-relay-control-result';control_passed=$true
                request_sha256=$fixture.request_sha256;launch_sha256=$fixture.launch_sha256;journal_sha256=$fixture.journal_sha256
                collection_cutoff_utc=$fixture.collection_cutoff_utc;wait_receipt_sha256=$wait.wait_receipt_sha256
                first_probe=$probe;heartbeat_sequence=$record.sequence;heartbeat_sha256=$digest;heartbeat_utc=$record.observed_utc
                last_phase='runtime/repaired';last_status='end';completed_success=$false
                native_completion_unproven=$true;mutation_authority=$false
            })
            return
        }
        throw 'No exact production relay heartbeat was downloaded during the hosted Finish wait.'
    }
}
