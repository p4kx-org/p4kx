param(
    [Parameter(Mandatory)][ValidateSet('Prepare','Hold','Capture','Verify')][string]$Stage,
    [Parameter(Mandatory)][string]$Directory
)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'msi-detached-control.ps1')
. (Join-Path $PSScriptRoot 'windows-msi-summary.ps1')

function New-P4kxHostedActivityFixture([string]$Root, $Identity, [string]$Tracking, [string]$Scripts) {
    $observer = Join-Path $Root 'installer-check/observer'
    $diagnostics = Join-Path $Root 'installer-check/diagnostics'
    foreach ($path in $observer,$diagnostics) { [void][IO.Directory]::CreateDirectory($path) }
    $epoch = [DateTimeOffset]::UtcNow
    $process = Get-Process -Id $PID
    try { $started = $process.StartTime.ToUniversalTime() } finally { $process.Dispose() }
    $deadline = $epoch.AddMinutes(3).ToString('o')
    $workerDigest = Get-P4kxDetachedDigest (Join-Path $Scripts 'check-msi.ps1')
    $requestPath = Join-Path $observer 'request.json'
    $unproven = @{schema=1;completed_success=$false;native_completion_unproven=$true;mutation_authority=$false}
    Write-P4kxDetachedReceipt $requestPath ($Identity + $unproven + @{
        role='native-msi-observer-request';mode='Lifecycle';purpose='synthetic-hosted-relay-control'
        prepared_at_utc=$started.ToString('o');deadline_utc=$deadline;observer_deadline_utc=$deadline
        tracking_sha256=$Tracking;script='check-msi.ps1';script_sha256=$workerDigest
    })
    $requestDigest = Get-P4kxDetachedReceiptDigest $requestPath
    $processIdentity = @{pid=$PID;started_utc_ticks=$started.Ticks;request_sha256=$requestDigest}
    Write-P4kxDetachedReceipt (Join-Path $observer 'handle.json') ($processIdentity + @{
        schema=1;role='native-msi-observer-handle'
    })
    Write-P4kxDetachedReceipt (Join-Path $observer 'parent-start.json') ($processIdentity + $unproven + @{
        role='native-msi-observer-parent-start';mode='Lifecycle';tracking_sha256=$Tracking
    })
    Write-P4kxDetachedReceipt (Join-Path $diagnostics 'diagnostic-start.json') ($Identity + $unproven + @{
        role='native-msi-diagnostic-start';parent_pid=$PID;worker_script='check-msi.ps1';worker_sha256=$workerDigest
        process_arch=[Runtime.InteropServices.RuntimeInformation]::ProcessArchitecture.ToString()
        deadline_utc=$deadline;worker_deadline_utc=$epoch.AddMinutes(2).ToString('o');budget_ms=120000
    })
    $context = New-P4kxMsiPhaseContext $diagnostics $Identity.target
    $null = Start-P4kxMsiPhase $context 'worker'
    $phase = Start-P4kxMsiPhase $context 'lifecycle/repair'
    Stop-P4kxMsiPhase $context $phase
    $phase = Start-P4kxMsiPhase $context 'runtime/repaired'
    Stop-P4kxMsiPhase $context $phase
    return $Identity + @{
        deadline_utc=$deadline;request_sha256=$requestDigest;journal_sha256=(Get-P4kxDetachedDigest $context.journal)
        journal=(Read-P4kxMsiPhaseJournal $context.journal)
    }
}

function Test-P4kxHostedActivityHeartbeat($Record, $Fixture, $Hold) {
    if ($Record.schema -ne 1 -or $Record.role -cne 'native-msi-lifecycle-diagnostic' -or
        $Record.revision -cne $Fixture.revision -or $Record.run -cne $Fixture.run -or
        $Record.attempt -cne $Fixture.attempt -or $Record.target -cne $Fixture.target -or
        !(Test-P4kxMsiSummaryNumber $Record.sequence 224 1) -or
        $Record.reason -cne 'heartbeat' -or $Record.request_status -cne 'bound' -or
        $Record.request_sha256 -cne $Fixture.request_sha256 -or $Record.activity_status -cne 'observed' -or
        $Record.diagnostic_only -ne $true -or $Record.native_completion_unproven -ne $true -or
        $Record.mutation_authority -ne $false -or $Record.terminal_observed -ne $false) { return $false }
    $stamp = ConvertFrom-P4kxMsiSummaryUtc $Record.observed_utc
    if ($null -eq $stamp -or $stamp -lt $Hold.started_utc -or $stamp -gt $Hold.finished_utc) { return $false }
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
    $env:P4KX_TARGET -cne 'aarch64-pc-windows-msvc' -or $env:GITHUB_SHA -cnotmatch '\A[0-9a-f]{40}\z' -or
    $env:GITHUB_RUN_ID -cnotmatch '\A[1-9][0-9]*\z' -or $env:GITHUB_RUN_ATTEMPT -cnotmatch '\A[1-9][0-9]*\z') {
    throw 'Hosted relay control requires a native Windows ARM64 Actions job.'
}
$identity = @{revision=$env:GITHUB_SHA;run=$env:GITHUB_RUN_ID;attempt=$env:GITHUB_RUN_ATTEMPT;target=$env:P4KX_TARGET}
Assert-P4kxNativeHost (Get-P4kxPlatform -Target $identity.target)
$tracking = Get-P4kxDetachedTrackingDigest
if (!$tracking) { throw 'The hosted tracking identity is absent.' }
$root = [IO.Path]::GetFullPath($Directory)
$evidence = Join-Path $root 'control-evidence'
$fixturePath = Join-Path $root 'fixture.json'
$holdPath = Join-Path $evidence 'hold.json'

switch ($Stage) {
    'Prepare' {
        if ([IO.Path]::Exists($root)) { throw 'Hosted relay control requires a fresh task.' }
        [void][IO.Directory]::CreateDirectory($evidence)
        & (Join-Path $PSScriptRoot 'stage-msi-finish-relay.ps1') -TaskDirectory $root
        $fixture = New-P4kxHostedActivityFixture $root $identity $tracking $PSScriptRoot
        Write-P4kxDetachedReceipt $fixturePath $fixture
        "P4KX_RELAY_CONTROL_DEADLINE_UTC=$($fixture.deadline_utc)" >> $env:GITHUB_ENV
    }
    'Hold' {
        $started = [DateTimeOffset]::UtcNow
        Start-Sleep -Seconds 95
        Write-P4kxDetachedReceipt $holdPath ($identity + @{
            schema=1;role='synthetic-native-msi-relay-hold';started_utc=$started.ToString('o')
            finished_utc=[DateTimeOffset]::UtcNow.ToString('o');mutation_authority=$false
        })
    }
    'Capture' {
        $path = Join-Path $root 'finish-relay/relay-status.json'
        $capture = $identity + @{schema=1;role='synthetic-native-msi-relay-local-status';status='missing';mutation_authority=$false}
        if ([IO.File]::Exists($path)) {
            $capture.status = 'invalid'
            try {
                if ((Get-Item -LiteralPath $path).Length -le 2KB) {
                    $record = Read-P4kxDetachedReceipt $path
                    if (ConvertTo-P4kxMsiSummaryRelayStatus $record $identity.revision $identity.run $identity.attempt $identity.target) {
                        $capture.status = 'observed'
                        $capture.relay_status = $record
                    }
                }
            } catch { $capture.status = 'unreadable' }
        }
        Write-P4kxDetachedReceipt (Join-Path $evidence 'local-status.json') $capture
    }
    'Verify' {
        $fixture = Read-P4kxDetachedReceipt $fixturePath
        $hold = Read-P4kxDetachedReceipt $holdPath
        foreach ($name in $identity.Keys) {
            if ($fixture[$name] -cne $identity[$name] -or $hold[$name] -cne $identity[$name]) {
                throw 'Hosted relay control fixture or hold run identity differs.'
            }
        }
        $hold.started_utc = ConvertFrom-P4kxMsiSummaryUtc $hold.started_utc
        $hold.finished_utc = ConvertFrom-P4kxMsiSummaryUtc $hold.finished_utc
        if (!$hold.started_utc -or !$hold.finished_utc -or $hold.finished_utc -le $hold.started_utc.AddSeconds(60)) {
            throw 'The foreground hold did not span a complete relay heartbeat interval.'
        }
        $request = Join-Path $root 'installer-check/observer/request.json'
        $journal = Join-Path $root 'installer-check/diagnostics/phase-journal.jsonl'
        if ((Get-P4kxDetachedReceiptDigest $request) -cne $fixture.request_sha256 -or
            (Get-P4kxDetachedDigest $journal) -cne $fixture.journal_sha256) {
            throw 'The control request or frozen journal changed during the hold.'
        }
        $capture = Read-P4kxDetachedReceipt (Join-Path $evidence 'local-status.json')
        $status = $capture.relay_status
        $uploaded = ConvertFrom-P4kxMsiSummaryUtc $status.observed_utc
        if ($capture.status -cne 'observed' -or $status.phase -cne 'publish-returned' -or
            $status.last_result -cne 'uploaded' -or $status.request_status -cne 'bound' -or
            !$uploaded -or $uploaded -lt $hold.started_utc -or $uploaded -gt $hold.finished_utc) {
            throw 'The local relay status does not show a completed upload during the held step.'
        }
        $remote = Join-Path $root 'downloaded-activity'
        $prefix = "windows-msi-activity-$($identity.run)-$($identity.attempt)-$($identity.target)-"
        foreach ($file in Get-ChildItem -LiteralPath $remote -Filter '*.json' -File) {
            if ($file.Name -cnotmatch ('\A' + [regex]::Escape($prefix) + '[0-9]{3}\.json\z')) { continue }
            $record = Read-P4kxDetachedReceipt $file.FullName
            if (!(Test-P4kxHostedActivityHeartbeat $record $fixture $hold)) { continue }
            if ($record.sequence -ne $status.publish_attempt -or
                $file.Name -cne ('{0}{1:d3}.json' -f $prefix,[int]$record.sequence)) { continue }
            $local = Join-Path (Join-Path $root 'finish-relay/activity') $file.Name
            $digest = Get-P4kxDetachedReceiptDigest $file.FullName
            if ($digest -cne (Get-P4kxDetachedReceiptDigest $local)) { throw 'The downloaded heartbeat differs from the original staged bytes.' }
            Write-P4kxDetachedReceipt (Join-Path $evidence 'result.json') ($identity + @{
                schema=1;role='synthetic-native-msi-relay-control-result';control_passed=$true
                request_sha256=$fixture.request_sha256;journal_sha256=$fixture.journal_sha256
                heartbeat_sequence=$record.sequence;heartbeat_sha256=$digest;heartbeat_utc=$record.observed_utc
                upload_returned_utc=$status.observed_utc
                last_phase='runtime/repaired';last_status='end';completed_success=$false
                native_completion_unproven=$true;mutation_authority=$false
            })
            return
        }
        throw 'No exact production relay heartbeat was downloaded during the held step.'
    }
}
