param([Parameter(Mandatory)][string]$Directory)
$ErrorActionPreference = 'Stop'

. (Join-Path $PSScriptRoot 'msi-observer-finish-wait-host.ps1')
. (Join-Path $PSScriptRoot 'msi-observer-finish-watchdog.ps1')

function Assert-P4kxFinishReceiptDigest([string]$Root) {
    $path = Join-Path $Root 'digest-fixture.json'
    $json = '{"schema":1}'
    $validAtLimit = $json.PadRight(16KB - 1) + [char]10
    foreach ($content in @('', $json, $validAtLimit)) {
        [IO.File]::WriteAllText($path, $content)
        if ((Get-P4kxDetachedReceiptDigest $path) -cne (Get-P4kxDetachedDigest $path)) {
            throw 'The bounded receipt digest changed the SHA-256 of the original bytes.'
        }
    }

    [IO.File]::AppendAllText($path, ' ')
    try {
        $null = Get-P4kxDetachedReceiptDigest $path
        throw 'An oversized Finish receipt was accepted for hashing.'
    } catch {
        if ($_.Exception.Message -cne 'Detached control receipt exceeds its metadata bound.') { throw }
    }
}

function Write-P4kxFinishLifecycleFixtureResult([string]$Path, [string]$Digest) {
    Write-P4kxDetachedReceipt $Path @{
        schema=1;role='native-msi-finish-lifecycle-control-response';request_sha256=$Digest
        completed_success=$false;native_completion_unproven=$true;mutation_authority=$false
    }
}

function New-P4kxFinishLifecycleFixture {
    param([string]$Root, [ValidateSet('Bound','Foreign','Stale','Hosted','LaunchReadFailure','Absent','Late','Watchdog','WatchdogFailure','SameStepBound','SameStepForeign','AcrossLaunchers')][string]$Case, [string]$ForeignDigest, [switch]$Unpublished)

    $caseRoot = [IO.Directory]::CreateDirectory((Join-Path $Root $Case)).FullName
    $invocation = Join-Path $caseRoot 'invocation.json'
    $output = Join-Path $caseRoot 'diagnostics'
    Write-P4kxDetachedReceipt $invocation @{
        Target=$env:P4KX_TARGET;Msi=(Join-Path $caseRoot 'nonexistent.msi');OutputDirectory=$output
    }
    $observer = Join-Path $caseRoot 'observer with spaces'
    $request = New-P4kxMsiObserverRequest $observer $invocation Lifecycle 0
    $requestPath = Join-Path $observer 'request.json'
    Write-P4kxDetachedReceipt $requestPath $request
    $digest = Get-P4kxDetachedDigest $requestPath
    $started = [DateTimeOffset]::UtcNow.UtcTicks
    Write-P4kxDetachedReceipt (Join-Path $observer 'handle.json') @{
        schema=1;role='native-msi-observer-handle';pid=$PID;started_utc_ticks=$started;request_sha256=$digest
    }
    $cutoff = Get-P4kxMsiFinishCutoff $request
    $finish = [IO.Directory]::CreateDirectory((Join-Path $observer 'finish-supervision')).FullName
    $launch = @{
        schema=1;role='native-msi-finish-supervisor-launch';request_sha256=$digest
        supervisor_pid=$PID;supervisor_started_utc_ticks=$started;cutoff_utc=$cutoff.ToString('o')
        mutation_authority=$false
    }
    if ($Case -ceq 'Foreign') { $launch.request_sha256 = $ForeignDigest }
    if ($Case -ceq 'Stale') { $launch.cutoff_utc = $cutoff.AddSeconds(-1).ToString('o') }
    Write-P4kxDetachedReceipt (Join-Path $finish 'launch.json') $launch
    $resultPath = Join-Path $finish 'result.json'
    if (-not $Unpublished) {
        Write-P4kxFinishLifecycleFixtureResult $resultPath $digest
    }
    return @{
        observer=$observer;output=$output;request=$request;digest=$digest;launch=$launch
        collection_cutoff=$cutoff.AddSeconds(3);result_path=$resultPath
        wait_path=(Join-Path $finish 'wait-result.json')
    }
}

function Read-P4kxFinishLifecycleObservation([string[]]$Lines) {
    foreach ($line in $Lines) {
        if ($line -cmatch '^\[P4KX-MSI-OBSERVER\](.+)$') {
            $Matches[1] | ConvertFrom-Json -AsHashtable -DateKind String
        }
    }
}

function Assert-P4kxFinishLifecycleObservation($Fixture, [string[]]$Lines) {
    $records = @(Read-P4kxFinishLifecycleObservation $Lines)
    $expected = @('finishWaitBinding.begin','finishWaitBinding.end','finishWaitPoll.begin','finishWaitPoll.end',
        'finishWaitDigest.begin','finishWaitDigest.end','finishWaitReceipt.begin','finishWaitReceipt.end')
    $observed = @($records | ForEach-Object { $_.stage + '.' + $_.status })
    if (($observed -join ' ') -cne ($expected -join ' ')) { throw 'Original Finish stage observations are missing or out of order.' }
    for ($index = 0; $index -lt $records.Count; $index++) {
        $record = $records[$index]
        $digest = if ($index -gt 0) { $Fixture.digest } else { '' }
        if ($record.schema -ne 1 -or $record.role -cne 'native-msi-observer-progress' -or
            $record.revision -cne $Fixture.request.revision -or $record.run -cne $Fixture.request.run -or
            $record.attempt -cne $Fixture.request.attempt -or $record.target -cne $Fixture.request.target -or
            $record.request_sha256 -cne $digest -or $record.binding_unproven -ne $true -or
            $record.completed_success -ne $false -or $record.native_completion_unproven -ne $true -or
            $record.mutation_authority -ne $false) {
            throw 'Finish progress lost its original observation-only identity.'
        }
    }
    $notices = @($Lines | ForEach-Object {
        if ($_ -cmatch '^::notice title=Native MSI Finish observation::phase=(\S+) status=(begin|end) completion=unproven$') {
            $Matches[1] + '.' + $Matches[2]
        }
    })
    $expected = foreach ($phase in @('predicate-setup','predicate-start','predicate-wait','predicate-cleanup','receipt-digest','wait-receipt')) {
        $phase + '.begin'
        $phase + '.end'
    }
    if (($notices -join ' ') -cne ($expected -join ' ')) { throw 'Original Finish predicate notices are missing or out of order.' }
}

function Assert-P4kxFinishLifecycleWait {
    param($Fixture, [string]$ResultDigest, [switch]$Hosted)
    $wait = Read-P4kxDetachedReceipt $Fixture.wait_path
    $probe = $wait.direct_probe
    $observed = ConvertFrom-P4kxMsiBudgetTimestamp $wait.observed_utc
    $started = [DateTimeOffset]::new([long]$Fixture.launch.supervisor_started_utc_ticks, [TimeSpan]::Zero)
    if ($wait.schema -ne 1 -or $wait.role -cne 'native-msi-finish-receipt-wait' -or
        $wait.request_sha256 -cne $Fixture.digest -or $wait.supervisor_pid -ne $Fixture.launch.supervisor_pid -or
        $wait.supervisor_started_utc_ticks -ne $Fixture.launch.supervisor_started_utc_ticks -or
        $wait.deadline_utc -cne $Fixture.collection_cutoff.ToString('o') -or
        $wait.result_sha256 -cne $ResultDigest -or (Get-P4kxDetachedDigest $Fixture.result_path) -cne $ResultDigest -or
        $observed -lt $started -or $observed -gt $Fixture.collection_cutoff -or $wait.mutation_authority -ne $false -or
        [IO.Path]::Exists($Fixture.output) -or [IO.Path]::Exists((Join-Path $Fixture.observer 'observer-result.json'))) {
        throw 'The Finish wait lost its bound observation-only result.'
    }
    if ($Hosted) {
        if ($wait.Contains('direct_probe')) { throw 'Hosted Finish receipt observation launched a direct probe.' }
    } elseif ($probe.signal_contract -cne 'direct-process-only' -or $probe.pid -le 0 -or $probe.pid -eq $PID -or
        $probe.started -ne $true -or $probe.exited -ne $true -or $probe.exit_code -ne 0 -or $probe.timed_out -ne $false) {
        throw 'The direct predicate control lost its process-lifetime evidence.'
    }
}

function Assert-P4kxFinishLaunchRefused($Fixture, [string]$Entrypoint) {
    $lines = [Collections.Generic.List[string]]::new()
    $failure = $null
    try {
        & $Entrypoint -Stage WaitFinish -Directory $Fixture.observer 6>&1 | ForEach-Object { $lines.Add($_.ToString()) }
    } catch { $failure = $_.Exception.Message }
    $records = @(Read-P4kxFinishLifecycleObservation $lines.ToArray())
    if ($failure -cne 'Finish supervisor launch differs from the original observer.' -or
        $records.Count -ne 1 -or $records[0].stage -cne 'finishWaitBinding' -or $records[0].status -cne 'begin' -or
        [IO.Path]::Exists($Fixture.wait_path) -or [IO.Path]::Exists($Fixture.output)) {
        throw 'A foreign or stale Finish launch reached the receipt wait.'
    }
}

function Assert-P4kxHostedFinishNotices([string[]]$Lines, [string[]]$Phases, [string]$InterruptedPhase) {
    $observed = @($Lines | ForEach-Object {
        if ($_ -cmatch '^::notice title=Native MSI hosted Finish phase::phase=(\S+) status=(begin|end) completion=unproven$') {
            $Matches[1] + '.' + $Matches[2]
        }
    })
    $expected = @(foreach ($phase in $Phases) { "$phase.begin"; "$phase.end" })
    if ($InterruptedPhase) { $expected += "$InterruptedPhase.begin" }
    if (($observed -join ' ') -cne ($expected -join ' ')) {
        throw 'Hosted Finish observation notices are missing, out of order or claim native completion.'
    }
}

function Assert-P4kxHostedFinishWait($Fixture) {
    $diagnostics = Split-Path -Parent $Fixture.wait_path
    $launchDigest = Get-P4kxDetachedReceiptDigest (Join-Path $diagnostics 'launch.json')
    $wrongCutoff = $Fixture.collection_cutoff.AddSeconds(1).ToString('o')
    try {
        Invoke-P4kxMsiHostedFinishWait -Directory $Fixture.observer -CollectionCutoffUtc $wrongCutoff -LaunchDigest $launchDigest
        throw 'Hosted Finish wait accepted a different collection cutoff.'
    } catch {
        if ($_.Exception.Message -cne 'Hosted Finish wait requires the original Lifecycle collection cutoff.') { throw }
    }

    $lines = @(& {
        function Start-Process { throw 'Hosted receipt observation attempted to launch a process.' }
        function New-P4kxPackageProcess { throw 'Hosted receipt observation constructed an owned process.' }
        function Start-Sleep([int]$Milliseconds) {
            if ($Milliseconds -lt 1 -or $Milliseconds -gt 100 -or [IO.File]::Exists($Fixture.result_path)) {
                throw 'Hosted Finish receipt polling exceeded its interval or repeated a completed read.'
            }
            Write-P4kxFinishLifecycleFixtureResult $Fixture.result_path $Fixture.digest
        }
        Invoke-P4kxMsiHostedFinishWait -Directory $Fixture.observer -CollectionCutoffUtc $Fixture.collection_cutoff.ToString('o') -LaunchDigest $launchDigest
    } 6>&1 | ForEach-Object { $_.ToString() })
    Assert-P4kxHostedFinishNotices $lines @('context-binding','launch-read','receipt-poll','receipt-digest','wait-receipt')
    $digest = Get-P4kxDetachedDigest $Fixture.result_path
    Assert-P4kxFinishLifecycleWait $Fixture $digest -Hosted
    $wait = Read-P4kxDetachedReceipt $Fixture.wait_path
    if ($wait.launch_sha256 -cne $launchDigest) { throw 'The direct wait lost the original launch digest.' }
    $entry = Join-Path $PSScriptRoot 'invoke-msi-observer.ps1'
    try {
        & $entry -Stage CollectFinish -Directory $Fixture.observer -LaunchDigest $launchDigest 6>$null
        throw 'The collector accepted a synthetic result as native success.'
    } catch {
        if ($_.Exception.Message -cne 'The bound Finish caller did not complete successfully within the original allowance.') { throw }
    }
    $wait.launch_sha256 = 'f' * 64
    [IO.File]::WriteAllText($Fixture.wait_path, ($wait | ConvertTo-Json -Compress))
    try {
        & $entry -Stage CollectFinish -Directory $Fixture.observer -LaunchDigest $launchDigest 6>$null
        throw 'The collector accepted a wait receipt from a different launch.'
    } catch {
        if ($_.Exception.Message -cne 'Finish requires the Wait receipt bound to the original launch digest.') { throw }
    }
    $wait.launch_sha256 = $launchDigest
    [IO.File]::WriteAllText($Fixture.wait_path, ($wait | ConvertTo-Json -Compress))
    if ([IO.Path]::Exists($Fixture.output)) { throw 'A refused hosted collection created acceptance evidence.' }
    foreach ($marker in 'waiter-ready.json','waiter-exit.json','waiter-admission.json') {
        if ([IO.File]::Exists((Join-Path $diagnostics $marker))) { throw 'The direct wait manufactured a detached waiter receipt.' }
    }
    foreach ($stage in 'finishWaitBinding','finishWaitPoll','finishWaitFirstProbe','finishWaitDigest','finishWaitReceipt') {
        foreach ($status in 'begin','end') {
            $progress = Read-P4kxDetachedReceipt (Join-Path $diagnostics "$stage-$status.json")
            if ($progress.stage -cne $stage -or $progress.status -cne $status -or
                $progress.request_sha256 -cne $Fixture.digest -or $progress.launch_sha256 -cne $launchDigest -or $progress.native_completion_unproven -ne $true -or
                $progress.completed_success -ne $false -or $progress.mutation_authority -ne $false) {
                throw 'Hosted Finish lost durable stage and request evidence.'
            }
        }
    }
    [IO.File]::AppendAllText($Fixture.result_path, ' ')
    try {
        Read-P4kxMsiSupervisedFinish $Fixture.observer -LaunchDigest $launchDigest 6>$null
        throw 'Changed terminal bytes passed the original Finish validation.'
    } catch {
        if ($_.Exception.Message -cne 'Finish requires the exact terminal receipt from its bounded wait.') { throw }
    }
}

function Assert-P4kxDirectFinishLaunchRefused([string]$Root, [string]$ForeignDigest) {
    $scope = [IO.Directory]::CreateDirectory((Join-Path $Root 'direct-refusals')).FullName
    foreach ($case in @(
        @{name='Bound';suffix='different';digest=('f' * 64);message='Finish launch bytes differ from the original supervisor launch stage.'},
        @{name='Bound';suffix='missing';digest='';message='Finish launch bytes differ from the original supervisor launch stage.'},
        @{name='Bound';suffix='malformed';digest='invalid';message='Finish launch bytes differ from the original supervisor launch stage.'},
        @{name='Foreign';suffix='foreign';message='Finish supervisor launch differs from the original observer.'}
    )) {
        $fixture = New-P4kxFinishLifecycleFixture (Join-Path $scope $case.suffix) $case.name -ForeignDigest $ForeignDigest
        $launch = Join-Path $fixture.observer 'finish-supervision/launch.json'
        $expected = if ($case.name -ceq 'Foreign') { Get-P4kxDetachedReceiptDigest $launch } else { $case.digest }
        $failure = $null
        try {
            Invoke-P4kxMsiHostedFinishWait -Directory $fixture.observer -CollectionCutoffUtc $fixture.collection_cutoff.ToString('o') -LaunchDigest $expected 6>$null
        } catch { $failure = $_.Exception.Message }
        if ($failure -cne $case.message -or [IO.File]::Exists($fixture.wait_path) -or [IO.Path]::Exists($fixture.output)) {
            throw 'The direct wait accepted a foreign launch or generated acceptance evidence on refusal.'
        }
    }
}

function Assert-P4kxHostedFinishLaunchReadFailure($Fixture) {
    $failure = @{message=$null}
    $lines = @(& {
        function Read-P4kxMsiFinishLaunch { throw 'Injected hosted Finish launch read failure.' }
        try {
            Invoke-P4kxMsiHostedFinishWait -Directory $Fixture.observer -CollectionCutoffUtc $Fixture.collection_cutoff.ToString('o')
        } catch { $failure.message = $_.Exception.Message }
    } 6>&1 | ForEach-Object { $_.ToString() })
    Assert-P4kxHostedFinishNotices $lines @('context-binding') -InterruptedPhase 'launch-read'
    if ($failure.message -cne 'Injected hosted Finish launch read failure.' -or
        [IO.File]::Exists($Fixture.wait_path) -or [IO.Path]::Exists($Fixture.output)) {
        throw 'Hosted Finish changed the read failure or wrote a terminal observation.'
    }
}

function Assert-P4kxHostedFinishWaitRefused($Fixture, [DateTimeOffset]$Cutoff) {
    $context = Get-P4kxMsiFinishContext $Fixture.observer
    $launch = Read-P4kxMsiFinishLaunch $context
    $context.collection_cutoff = $Cutoff
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $failure = @{message=$null}
    $lines = @(& {
        try { Wait-P4kxMsiFinishReceipt $context $launch -Hosted }
        catch { $failure.message = $_.Exception.Message }
    } 6>&1 | ForEach-Object { $_.ToString() })
    if ($failure.message -cne 'The bound Finish supervisor produced no result within the original allowance.') {
        throw 'Missing or late terminal bytes passed the hosted wait or emitted a different error.'
    }
    Assert-P4kxHostedFinishNotices $lines @('receipt-poll','wait-receipt')
    $wait = Read-P4kxDetachedReceipt $Fixture.wait_path
    if ($clock.ElapsedMilliseconds -gt 5000 -or $wait.schema -ne 1 -or $wait.role -cne 'native-msi-finish-receipt-wait' -or
        $wait.deadline_utc -cne $Cutoff.ToString('o') -or $wait.request_sha256 -cne $Fixture.digest -or
        $wait.supervisor_pid -ne $launch.supervisor_pid -or $wait.supervisor_started_utc_ticks -ne $launch.supervisor_started_utc_ticks -or
        $null -ne $wait.result_sha256 -or $wait.Contains('direct_probe') -or $wait.mutation_authority -ne $false) {
        throw 'The hosted wait did not preserve bounded negative observation evidence.'
    }
}

function Assert-P4kxHostedFinishWatchdogBinding($Fixture, [switch]$WrongCutoff) {
    $cutoff = if ($WrongCutoff) { $Fixture.collection_cutoff.AddSeconds(1) } else { $Fixture.collection_cutoff }
    $code = Invoke-P4kxMsiHostedFinishWatchdog -Directory $Fixture.observer -CollectionCutoffUtc $cutoff.ToString('o')
    $diagnostics = Split-Path -Parent $Fixture.wait_path
    if ($WrongCutoff) {
        $stderr = [IO.File]::ReadAllText((Join-Path $diagnostics 'host-stderr.log'))
        if ($code -ne 1 -or $stderr -cnotmatch 'Hosted Finish wait requires the original Lifecycle collection cutoff.' -or
            [IO.File]::Exists($Fixture.wait_path)) { throw 'The native watchdog lost the bound child cutoff rejection.' }
    } else {
        $stdout = [IO.File]::ReadAllText((Join-Path $diagnostics 'host-stdout.log'))
        if ($code -ne 0 -or $stdout -cnotmatch 'The bound terminal receipt was observed. Native completion is unproven.') {
            throw 'The native watchdog did not preserve the successful observation-only child exit.'
        }
        Assert-P4kxFinishLifecycleWait $Fixture (Get-P4kxDetachedDigest $Fixture.result_path) -Hosted
    }
}

function Assert-P4kxBoundSameStepFinishWait($Fixture, [switch]$WrongDigest) {
    $diagnostics = Split-Path -Parent $Fixture.wait_path
    $expected = Get-P4kxDetachedReceiptDigest (Join-Path $diagnostics 'launch.json')
    $provided = if ($WrongDigest) { '0'*64 } else { $expected }
    $failure = $null
    try {
        Invoke-P4kxMsiBoundFinishWait -Directory $Fixture.observer -CollectionCutoffUtc $Fixture.collection_cutoff.ToString('o') -LaunchDigest $provided
    } catch { $failure = $_.Exception.Message }
    if ($WrongDigest) {
        $stderr = [IO.File]::ReadAllText((Join-Path $diagnostics 'host-stderr.log'))
        if ($failure -cne 'Hosted Finish bound receipt observer failed with exit code 1.' -or
            $stderr -cnotmatch 'Finish launch bytes differ from the original supervisor launch stage.' -or
            [IO.File]::Exists($Fixture.wait_path)) { throw 'The owned same-step Wait accepted a foreign launch digest.' }
        return
    }
    if ($failure) { throw $failure }
    Assert-P4kxFinishLifecycleWait $Fixture (Get-P4kxDetachedReceiptDigest $Fixture.result_path) -Hosted
    $wait = Read-P4kxDetachedReceipt $Fixture.wait_path
    if ($wait.launch_sha256 -cne $expected -or [IO.File]::Exists((Join-Path $diagnostics 'waiter-ready.json'))) {
        throw 'The owned same-step Wait lost its original launch binding or started a detached readiness handoff.'
    }
}

function Assert-P4kxHostedFinishAcrossLaunchers($Fixture) {
    $PSNativeCommandUseErrorActionPreference = $false
    $observer = Join-Path $PSScriptRoot 'invoke-msi-finish-observation.ps1'
    $shellArguments = @('-NoLogo','-NoProfile','-NonInteractive','-File',$observer)
    $cutoff = $Fixture.collection_cutoff.ToString('o')
    $binding = @('-Directory',$Fixture.observer,'-CollectionCutoffUtc',$cutoff)
    $scriptBinding = @{Directory=$Fixture.observer;CollectionCutoffUtc=$cutoff}
    $digest = & ([Environment]::ProcessPath) @shellArguments -Stage Start @binding
    if ($LASTEXITCODE -ne 0 -or $digest -cnotmatch '^[0-9a-f]{64}$') {
        throw 'The first Finish shell did not exit with a single original readiness digest.'
    }
    $directory = Split-Path -Parent $Fixture.wait_path
    $readyPath = Join-Path $directory 'waiter-ready.json'
    $exitPath = Join-Path $directory 'waiter-exit.json'
    $ready = Read-P4kxMsiHostedFinishReady $readyPath $Fixture.collection_cutoff $digest
    $worker = Get-Process -Id $ready.waiter_pid
    try {
        if ($worker.StartTime.ToUniversalTime().Ticks -ne $ready.waiter_started_utc_ticks -or
            $ready.request_sha256 -cne $Fixture.digest -or
            $ready.launch_sha256 -cne (Get-P4kxDetachedReceiptDigest (Join-Path $directory 'launch.json')) -or
            [IO.File]::Exists($exitPath) -or [IO.File]::Exists($Fixture.wait_path)) {
            throw 'The observed waiter did not stay live after its launcher, or readiness claimed completion.'
        }
    } finally { $worker.Dispose() }
    try {
        & $observer -Stage Wait @scriptBinding -ReadyDigest ('b'*64)
        throw 'A foreign readiness digest was accepted.'
    } catch {
        if ($_.Exception.Message -cne 'Finish readiness bytes differ from the original launch stage.') { throw }
    } finally {
        Write-P4kxFinishLifecycleFixtureResult $Fixture.result_path $Fixture.digest
    }
    & ([Environment]::ProcessPath) @shellArguments -Stage Wait @binding -ReadyDigest $digest
    if ($LASTEXITCODE -ne 0) { throw 'The second Finish shell rejected the timely bound child exit.' }
    Assert-P4kxFinishLifecycleWait $Fixture (Get-P4kxDetachedReceiptDigest $Fixture.result_path) -Hosted
    $expired = [DateTimeOffset]::UtcNow.AddSeconds(-1).ToString('o')
    try {
        & $observer -Stage Wait -Directory $Fixture.observer -CollectionCutoffUtc $expired -ReadyDigest $digest
        throw 'An expired original Finish wait was accepted.'
    } catch {
        if ($_.Exception.Message -cne 'Native MSI diagnostic deadline expired or exceeds its job budget.') { throw }
    }
    [IO.File]::AppendAllText($Fixture.wait_path, [char]10)
    try {
        & $observer -Stage Wait @scriptBinding -ReadyDigest $digest
        throw 'Changed wait receipt bytes were accepted.'
    } catch {
        if ($_.Exception.Message -cne 'The original Finish waiter exit proof is late, foreign or unsuccessful.') { throw }
    }
    try {
        & $observer -Stage Start @scriptBinding
        throw 'A duplicate Finish waiter launch was accepted.'
    } catch {
        if ($_.Exception.Message -cne 'A Finish waiter was already admitted for this launch.') { throw }
    }
}

function Assert-P4kxHistoricalUninstallObservation($Phase) {
    $name = 'lifecycle/historical-uninstall'
    $prior = Start-P4kxMsiPhase $Phase 'lifecycle/previous-install'
    $foreignWait = Start-P4kxMsiPhase $Phase 'msiexec/wait'
    Stop-P4kxMsiPhase $Phase $foreignWait
    Stop-P4kxMsiPhase $Phase $prior
    $absent = Read-P4kxMsiOriginalBoundary $Phase.journal $Phase.target $name
    if ($absent.historical_uninstall.transaction.state -cne 'notObserved' -or
        $absent.historical_uninstall.client_wait.state -cne 'notObserved') { throw 'An unrelated MSI wait satisfied the historical uninstall boundary.' }

    $uninstall = Start-P4kxMsiPhase $Phase $name
    $clientWait = Start-P4kxMsiPhase $Phase 'msiexec/wait'
    $active = (Read-P4kxMsiOriginalBoundary $Phase.journal $Phase.target $name).historical_uninstall
    if ($active.transaction.state -cne 'begin' -or $active.client_wait.state -cne 'begin' -or
        $active.client_wait.begin.parent -ne $active.transaction.begin.id -or $active.client_wait.end -or
        $active.transaction.end) { throw 'The active markers lost the original uninstall and client identities.' }

    Stop-P4kxMsiPhase $Phase $clientWait
    $separate = (Read-P4kxMsiOriginalBoundary $Phase.journal $Phase.target $name).historical_uninstall
    if ($separate.transaction.state -cne 'begin' -or $separate.client_wait.state -cne 'end' -or
        $separate.client_wait.end.id -ne $active.client_wait.begin.id) { throw 'A client wait end was not preserved separately from the transaction.' }

    Stop-P4kxMsiPhase $Phase $uninstall
    $closed = Read-P4kxMsiOriginalBoundary $Phase.journal $Phase.target $name
    if ($closed.status -cne 'reached' -or $closed.historical_uninstall.transaction.state -cne 'end' -or
        $closed.historical_uninstall.transaction.end.id -ne $active.transaction.begin.id -or
        $closed.historical_uninstall.client_wait.end.sequence -ge $closed.historical_uninstall.transaction.end.sequence) {
        throw 'The historical uninstall did not close after its original client wait.'
    }
    try {
        $null = Read-P4kxMsiOriginalBoundary $Phase.journal 'aarch64-pc-windows-msvc' $name
        throw 'The historical uninstall accepted a foreign CPU journal.'
    } catch {
        if ($_.Exception.Message -cne 'Original phase journal CPU or target differs.') { throw }
    }
}

function Assert-P4kxPassiveFinishSamples([string]$Root) {
    . (Join-Path $PSScriptRoot 'msi-native-progress-liveness.ps1')
    foreach ($target in 'x86_64-pc-windows-msvc','aarch64-pc-windows-msvc') {
        $platform = Get-P4kxPlatform -Target $target
        $arch = ([Runtime.InteropServices.Architecture]$platform.runner_arch).ToString()
        $caseRoot = [IO.Directory]::CreateDirectory((Join-Path $Root "passive-$target")).FullName
        $first = Join-Path $caseRoot 'first.jsonl'
        $second = Join-Path $caseRoot 'second.jsonl'
        $frames = @(
            @{schema=1;id=1;parent=0;sequence=1;phase='worker';status='begin';utc_ms=1000;elapsed_ms=0;target=$target;process_arch=$arch}
            @{schema=1;id=2;parent=1;sequence=2;phase='msiexec/wait';status='begin';utc_ms=1001;elapsed_ms=1;target=$target;process_arch=$arch}
            @{schema=1;id=2;parent=1;sequence=3;phase='msiexec/wait';status='end';utc_ms=1002;elapsed_ms=2;target=$target;process_arch=$arch}
            @{schema=1;id=1;parent=0;sequence=4;phase='worker';status='end';utc_ms=1003;elapsed_ms=3;target=$target;process_arch=$arch}
        )
        $lines = @($frames | ForEach-Object { ($_ | ConvertTo-Json -Compress) + [char]10 })
        [IO.File]::WriteAllText($first, ($lines[0..1] -join ''))
        $early = Read-P4kxMsiFinishJournalSample $first $target @{
            status='captured';bytes=(Get-Item -LiteralPath $first).Length;sha256=(Get-P4kxDetachedDigest $first)
        }
        foreach ($count in 2,3,4) {
            [IO.File]::WriteAllText($second, ($lines[0..($count-1)] -join ''))
            $late = Read-P4kxMsiFinishJournalSample $second $target @{
                status='captured';bytes=(Get-Item -LiteralPath $second).Length;sha256=(Get-P4kxDetachedDigest $second)
            }
            $change = Get-P4kxMsiFinishJournalChange $early $late $second
            $expectedChange = if ($count -eq 2) { 'unchanged' } else { 'advanced' }
            $expectedTerminal = if ($count -eq 4) { 'end' } else { $null }
            if ($early.events -ne 2 -or $late.events -ne $count -or $change -cne $expectedChange -or
                $late.terminal_journal_state -cne $expectedTerminal) {
                throw 'The passive sample misclassified the unchanged, advancing or terminal journal.'
            }
        }

        $foreign = if ($arch -ceq 'X64') { 'Arm64' } else { 'X64' }
        [IO.File]::WriteAllText($second, (($lines -join '').Replace($arch,$foreign)))
        $capture = @{ status='captured';bytes=(Get-Item -LiteralPath $second).Length;sha256=(Get-P4kxDetachedDigest $second) }
        $late = Read-P4kxMsiFinishJournalSample $second $target $capture
        if ($null -ne $late.events -or !$late.failure_type -or (Get-P4kxMsiFinishJournalChange $early $late $second) -cne 'unavailable') {
            throw 'The passive sample attributed a foreign CPU journal to the original worker.'
        }
        [IO.File]::WriteAllText($second, (($lines -join '').Replace('1001','1004')))
        $capture = @{ status='captured';bytes=(Get-Item -LiteralPath $second).Length;sha256=(Get-P4kxDetachedDigest $second) }
        $late = Read-P4kxMsiFinishJournalSample $second $target $capture
        if ((Get-P4kxMsiFinishJournalChange $early $late $second) -cne 'notAppendOnly') {
            throw 'The passive sample treated a rewritten original journal as advancement.'
        }
    }

    $self = [Diagnostics.Process]::GetCurrentProcess()
    try { $ticks = $self.StartTime.ToUniversalTime().Ticks } finally { $self.Dispose() }
    if ((Get-P4kxMsiObservedProcess $PID $ticks).state -cne 'running' -or
        (Get-P4kxMsiObservedProcess $PID ($ticks-1)).state -cne 'pidReused') {
        throw 'The passive sample failed to distinguish a reused original PID.'
    }
    'PASS: Passive Finish samples distinguish unchanged and advancing journals, terminal observations, rewrites and PID reuse on both CPUs.'
}

function Assert-P4kxFinishLaunchCheckpoint([string]$Root) {
    $caseRoot = [IO.Directory]::CreateDirectory((Join-Path $Root 'live-launch')).FullName
    $fixture = New-P4kxFinishLifecycleFixture $caseRoot Bound
    $script = Join-Path $PSScriptRoot 'observe-msi-finish-launch.ps1'
    $checkpoint = Join-Path $fixture.observer 'checkpoints/04'
    $handlePath = Join-Path $fixture.observer 'handle.json'
    $self = [Diagnostics.Process]::GetCurrentProcess()
    try { $started = $self.StartTime.ToUniversalTime().Ticks } finally { $self.Dispose() }
    $handle = Read-P4kxDetachedReceipt $handlePath
    $handle.started_utc_ticks = $started
    $handle.executable = [Environment]::ProcessPath
    [IO.File]::WriteAllText($handlePath,($handle | ConvertTo-Json -Compress))
    $supervision = Join-Path $fixture.observer 'finish-supervision'
    $launchPath = Join-Path $supervision 'launch.json'
    $fixture.launch.supervisor_started_utc_ticks = $started
    [IO.File]::WriteAllText($launchPath,($fixture.launch | ConvertTo-Json -Compress))
    $launchDigest = Get-P4kxDetachedReceiptDigest $launchPath
    $cutoff = $fixture.collection_cutoff.ToString('o')
    $binding = @{Directory=$fixture.observer;CollectionCutoffUtc=$cutoff}
    try {
        & $script @binding -LaunchDigest ('f' * 64)
        throw 'The live checkpoint accepted a foreign launch digest.'
    } catch {
        if ($_.Exception.Message -cne 'Finish launch bytes differ from the original supervisor launch stage.' -or [IO.Path]::Exists($checkpoint)) { throw }
    }

    $diagnostics = [IO.Directory]::CreateDirectory((Join-Path $fixture.output 'diagnostics')).FullName
    $phase = New-P4kxMsiPhaseContext $diagnostics $fixture.request.target
    $null = Start-P4kxMsiPhase $phase 'worker'
    if ($phase.target -ceq 'x86_64-pc-windows-msvc') { Assert-P4kxHistoricalUninstallObservation $phase }
    $savedImage = $env:ImageVersion
    $savedRunner = $env:RUNNER_VERSION
    try {
        $env:ImageVersion = '20261116.315.1'
        $env:RUNNER_VERSION = 'invalid value'
        & $script @binding -LaunchDigest $launchDigest
    } finally {
        $env:ImageVersion = $savedImage
        $env:RUNNER_VERSION = $savedRunner
    }
    $postLaunch = Read-P4kxDetachedReceipt (Join-Path $checkpoint 'post-launch.json')
    $captured = Read-P4kxDetachedReceipt (Join-Path $checkpoint 'checkpoint.json')
    if ($postLaunch.role -cne 'native-msi-finish-launch-checkpoint' -or $postLaunch.request_sha256 -cne $fixture.digest -or
        $postLaunch.launch_sha256 -cne $launchDigest -or $postLaunch.ContainsKey('readiness_sha256') -or
        $postLaunch.collection_cutoff_utc -cne $cutoff -or
        $postLaunch.checkpoint_sha256 -cne (Get-P4kxDetachedReceiptDigest (Join-Path $checkpoint 'checkpoint.json')) -or
        $postLaunch.samples.budget_ms -ne 15000 -or $postLaunch.samples.journal_change -cne 'unchanged' -or
        $postLaunch.samples.early.journal.events -ne $phase.sequence -or
        $postLaunch.samples.late.journal.events -ne $phase.sequence -or
        $postLaunch.samples.late.journal.capture.sha256 -cne $captured.files['phase-journal.jsonl'].sha256 -or
        $postLaunch.samples.early.supervisor.state -cne 'running' -or
        $postLaunch.samples.late.supervisor.state -cne 'running' -or
        $postLaunch.processes.Count -ne 1 -or $postLaunch.processes.supervisor.state -cne 'running' -or
        $postLaunch.processes.supervisor.pid -ne $PID -or $postLaunch.processes.supervisor.started_utc_ticks -ne $started -or
        $postLaunch.runner.image_version -cne '20261116.315.1' -or $postLaunch.runner.ContainsKey('runner_version') -or
        $postLaunch.completed_success -ne $false -or $postLaunch.native_completion_unproven -ne $true -or $postLaunch.mutation_authority -ne $false -or
        $captured.journal.events -ne $phase.sequence -or $captured.journal.terminal -or
        $captured.files['phase-journal.jsonl'].sha256 -cne (Get-P4kxDetachedDigest $phase.journal) -or
        $postLaunch.files['result.json'].sha256 -cne (Get-P4kxDetachedReceiptDigest $fixture.result_path) -or
        $postLaunch.files['wait-result.json'].status -cne 'absent' -or
        [IO.File]::Exists($fixture.wait_path)) { throw 'The live checkpoint altered or lost the original bound observation.' }
    if ($phase.target -ceq 'x86_64-pc-windows-msvc') {
        $observed = $postLaunch.historical_uninstall
        $archived = (Read-P4kxMsiOriginalBoundary (Join-Path $checkpoint 'phase-journal.jsonl') $phase.target 'lifecycle/historical-uninstall').historical_uninstall
        if ($null -eq $observed -or $observed.budget_ms -ne 15000 -or $observed.wait_failure_type -or
            $observed.journal_failure_type -or $observed.journal_present -ne $true -or
            $observed.transaction.state -cne 'end' -or $observed.client_wait.state -cne 'end' -or
            $observed.transaction.end.sequence -ne $archived.transaction.end.sequence -or
            $observed.client_wait.end.sequence -ne $archived.client_wait.end.sequence) {
            throw 'The signed live receipt did not retain both original phase boundaries.'
        }
    } elseif ($postLaunch.ContainsKey('historical_uninstall')) { throw 'An ARM64 checkpoint ran the AMD64-only observer.' }
    try {
        & $script @binding -LaunchDigest $launchDigest
        throw 'The live checkpoint overwrote an existing sequence.'
    } catch {
        if ($_.Exception.Message -cne 'MSI observer checkpoint sequence must be fresh.') { throw }
    }
    'PASS: Live Finish checkpoint binds the exact original launch, observes original processes and journal, and remains observation only.'
}

$root = [IO.Path]::GetFullPath($Directory)
if (-not $IsWindows -or [IO.Path]::Exists($root)) { throw 'The Lifecycle Finish control requires a fresh native Windows directory.' }
$null = New-Item -ItemType Directory -Path $root
Assert-P4kxFinishReceiptDigest $root
$budget = New-P4kxMsiStepBudget $env:P4KX_MSI_DIAGNOSTIC_DEADLINE_UTC
$savedMinutes = $env:P4KX_MSI_STEP_MINUTES
$savedComputed = $env:P4KX_MSI_STEP_COMPUTED_AT_UTC
$savedActions = $env:GITHUB_ACTIONS
$savedRunner = $env:RUNNER_ENVIRONMENT
try {
    $env:GITHUB_ACTIONS = 'true'
    $env:RUNNER_ENVIRONMENT = 'github-hosted'
    $env:P4KX_MSI_STEP_MINUTES = [string]$budget.minutes
    $env:P4KX_MSI_STEP_COMPUTED_AT_UTC = $budget.computed_at_utc
    $entry = Join-Path $PSScriptRoot 'invoke-msi-observer.ps1'
    $bound = New-P4kxFinishLifecycleFixture $root Bound
    $digest = Get-P4kxDetachedDigest $bound.result_path
    $lines = @(& $entry -Stage WaitFinish -Directory $bound.observer 6>&1 | ForEach-Object { $_.ToString() })
    Assert-P4kxFinishLifecycleObservation $bound $lines
    Assert-P4kxFinishLifecycleWait $bound $digest
    Assert-P4kxFinishLaunchRefused (New-P4kxFinishLifecycleFixture $root Foreign -ForeignDigest $bound.digest) $entry
    Assert-P4kxFinishLaunchRefused (New-P4kxFinishLifecycleFixture $root Stale) $entry
    Assert-P4kxHostedFinishWait (New-P4kxFinishLifecycleFixture $root Hosted -Unpublished)
    Assert-P4kxHostedFinishLaunchReadFailure (New-P4kxFinishLifecycleFixture $root LaunchReadFailure -Unpublished)
    Assert-P4kxHostedFinishWaitRefused (New-P4kxFinishLifecycleFixture $root Absent -Unpublished) ([DateTimeOffset]::UtcNow.AddMilliseconds(150))
    Assert-P4kxHostedFinishWaitRefused (New-P4kxFinishLifecycleFixture $root Late) ([DateTimeOffset]::UtcNow.AddSeconds(-1))
    Assert-P4kxHostedFinishWatchdogBinding (New-P4kxFinishLifecycleFixture $root Watchdog)
    Assert-P4kxHostedFinishWatchdogBinding (New-P4kxFinishLifecycleFixture $root WatchdogFailure) -WrongCutoff
    Assert-P4kxBoundSameStepFinishWait (New-P4kxFinishLifecycleFixture $root SameStepBound)
    Assert-P4kxBoundSameStepFinishWait (New-P4kxFinishLifecycleFixture $root SameStepForeign) -WrongDigest
    Assert-P4kxHostedFinishAcrossLaunchers (New-P4kxFinishLifecycleFixture $root AcrossLaunchers -Unpublished)
    Assert-P4kxDirectFinishLaunchRefused $root $bound.digest
    Assert-P4kxPassiveFinishSamples $root
    Assert-P4kxFinishLaunchCheckpoint $root
    'PASS: Lifecycle WaitFinish verified its bound receipt, refused foreign and stale sources, retained missing or late observations, and exercised the native watchdog child.'
} finally {
    $env:P4KX_MSI_STEP_MINUTES = $savedMinutes
    $env:P4KX_MSI_STEP_COMPUTED_AT_UTC = $savedComputed
    $env:GITHUB_ACTIONS = $savedActions
    $env:RUNNER_ENVIRONMENT = $savedRunner
}
