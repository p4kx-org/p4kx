. (Join-Path $PSScriptRoot 'windows-msi-summary.ps1')
$ErrorActionPreference = 'Stop'

$null = & (Join-Path $PSScriptRoot 'test-msi-state-observations.ps1')

$run = '123'
$attempt = '2'
$revision = 'a' * 40
$target = 'x86_64-pc-windows-msvc'
$url = "https://github.com/p4kx-org/p4kx/actions/runs/$run"
$receipt = @{
    schema = 1; role = 'native-msi-lifecycle-diagnostic'; revision = $revision; run = $run
    attempt = $attempt; target = $target; sequence = 8; diagnostic_only = $true
    native_completion_unproven = $true; mutation_authority = $false
    observed_utc = '2026-12-01T04:05:06.789Z'; reason = 'heartbeat'; finish_relay_status = 'active'
    finish_launch_activity = @{status = 'observed'; last = @{stage = 'finishLaunchReceipt'; status = 'end'}}
    request_status = 'bound'; request_sha256 = 'f' * 64
    activity_status = 'observed'
    activity = @{
        journal = @{status = 'observed'; events = 3; last_event = @{
            phase = 'msiexec/wait'; status = 'begin'; sequence = 3
            utc_ms = [DateTimeOffset]::Parse('2026-12-01T04:05:05Z').ToUnixTimeMilliseconds()
        }}
        engine = @{operation = 'rollback'; status = 'observed'; events = @(
            @{event = 'action_end'; action = 'InstallValidate'; return_value = 1},
            @{event = 'action_start'; action = 'InstallFinalize'},
            @{event = 'action_start'; action = 'UNSTRUCTURED-MSI-ACTION'; text = 'RAW-LOG-CONTENT'}
        )}
    }
}
$jobName = "Native Windows packages / Execute Windows packages / Execute native Windows packages ($target)"
$job = @{
    name = $jobName; run_id = [long]$run; run_attempt = 2; id = 100L; status = 'completed'; conclusion = 'cancelled'
    steps = @(
        @{number = 24; name = 'Finish the original native MSI lifecycle'; status = 'in_progress'; conclusion = $null}
        @{number = 25; name = 'Upload final original MSI lifecycle evidence'; status = 'completed'; conclusion = 'skipped'}
        @{number = 26; name = 'UNSTRUCTURED-STEP-NAME'; status = 'completed'; conclusion = 'success'}
    )
}
$jobs = @(
    $job, ($job + @{ignored = $true} | ForEach-Object { $_.name = 'Control / Execute native Windows packages'; $_ }),
    @{name = $jobName; run_id = [long]$run; run_attempt = 1; id = 101L}
)

function New-Artifact([long]$Id, [string]$Name, [long]$ArchiveRun = 123, [string]$CreatedUtc = '2026-12-01T04:05:06Z') {
    return @{id = $Id; name = $Name; expired = $false; workflow_run = @{id = $ArchiveRun}; created_at = $CreatedUtc}
}

$artifacts = @(
    (New-Artifact 201 "windows-msi-activity-123-2-$target-005.json"),
    (New-Artifact 202 "windows-msi-activity-123-2-$target-008.json"),
    (New-Artifact 203 "windows-msi-activity-123-1-$target-100.json"),
    (New-Artifact 204 "windows-msi-activity-123-2-$target-999.json" 999),
    (New-Artifact 205 "windows-msi-finish-relay-123-2-$target-06.json"),
    (New-Artifact 206 "windows-msi-observer-123-2-$target-pre-finish"),
    (New-Artifact 207 "windows-msi-observer-123-1-$target-final"),
    (New-Artifact 208 "windows-msi-finish-relay-123-2-$target-worker-finishWaitFirstProbe-begin.json" -CreatedUtc '2026-12-01T04:05:05Z'),
    (New-Artifact 209 "windows-msi-finish-relay-123-2-$target-worker-finishWaitPoll-begin.json"),
    (New-Artifact 210 "windows-msi-finish-relay-123-1-$target-worker-finishWaitReceipt-end.json" -CreatedUtc '2026-12-01T04:06:00Z'),
    (New-Artifact 211 "windows-msi-finish-relay-123-2-$target-wait-finishWaitReceipt-end.json" -CreatedUtc '2026-12-01T04:06:00Z')
)

$row = Get-P4kxMsiSummaryRow AMD64 $target $revision $run $attempt $url $jobs $artifacts {
    param($Artifact)
    if ($Artifact.id -ne 202) { throw 'The newest exact-attempt artifact was not selected.' }
    $receipt
}
if ($row -cnotmatch '\[cancelled\].*/job/100\)' -or $row -cnotmatch 'Finish lifecycle \(in_progress\)' -or
    $row -cnotmatch '2026-12-01 04:05:06 UTC, heartbeat, request bound, relay active, finishLaunchReceipt/end, MSI rollback, InstallFinalize start, worker event 3 msiexec/wait/begin' -or
    $row -cnotmatch '/artifacts/202\)' -or $row -cnotmatch '/artifacts/205\)' -or $row -cnotmatch '/artifacts/206\)' -or
    $row -cmatch 'RAW-LOG-CONTENT|UNSTRUCTURED-(STEP-NAME|MSI-ACTION)|InstallValidate|/artifacts/(201|203|204|207|208|209|210|211)\)') {
    throw 'The native MSI summary did not preserve the exact attempt and permitted activity.'
}

$cancelledJob = $job + @{
    started_at = '2026-12-01T04:02:00Z'; completed_at = '2026-12-01T04:47:00Z'
}
$cancelledRow = Get-P4kxMsiSummaryRow AMD64 $target $revision $run $attempt $url @($cancelledJob) $artifacts { $receipt }
if ($cancelledRow -cnotmatch 'No final evidence(?:[^|]+)42 min without a newer verified observation before job ended' -or
    $cancelledRow -cnotmatch 'Finish lifecycle \(in_progress\)') {
    throw 'The summary must distinguish a cancelled job from its last independently retained native observation.'
}
$lateObservation = $receipt.Clone()
$lateObservation.observed_utc = '2026-12-01T04:47:01.001Z'
$lateRow = Get-P4kxMsiSummaryRow AMD64 $target $revision $run $attempt $url @($cancelledJob) $artifacts { $lateObservation }
if ($lateRow -cmatch 'min without a newer verified observation') {
    throw 'The summary must not report a positive unobserved interval for a sample after job completion.'
}

$fallbackArtifacts = $artifacts + @(
    (New-Artifact 212 "windows-msi-activity-123-2-$target-010.json"),
    (New-Artifact 213 "windows-msi-activity-123-2-$target-009.json")
)
$readIds = [Collections.Generic.List[long]]::new()
$fallback = Get-P4kxMsiSummaryRow AMD64 $target $revision $run $attempt $url $jobs $fallbackArtifacts {
    param($Artifact)
    $readIds.Add($Artifact.id)
    if ($Artifact.id -eq 213) { return $receipt }
    if ($Artifact.id -eq 202) { return $receipt }
}
if (($readIds -join ',') -cne '212,213,202' -or $fallback -cnotmatch '\[Activity 8\].*/artifacts/202\)' -or
    $fallback -cmatch '/artifacts/(212|213)\)') {
    throw 'The fallback did not select the newest verified receipt among three exact-attempt candidates.'
}
$readIds.Clear()
$unavailable = Get-P4kxMsiSummaryRow AMD64 $target $revision $run $attempt $url $jobs $fallbackArtifacts {
    param($Artifact)
    $readIds.Add($Artifact.id)
}
if (($readIds -join ',') -cne '212,213,202' -or $unavailable -cnotmatch 'Activity receipt unavailable or unverified' -or
    $unavailable -cmatch '\[Activity [0-9]+\]') {
    throw 'The fallback exceeded its download budget or published an unverified activity link.'
}

$otherCpu = Get-P4kxMsiSummaryRow ARM64 aarch64-pc-windows-msvc $revision $run $attempt $url $jobs $artifacts {
    throw 'The other CPU evidence must not be accessed.'
}
if ($otherCpu -cne '| ARM64 | Unavailable for this attempt | — | Unavailable | — |') {
    throw 'A prior attempt or different CPU supplied missing exact-attempt evidence.'
}

$engine = $receipt.activity.engine
$engine.events = @(
    @{event = 'action_end'; action = 'InstallFinalize'; return_value = 3},
    @{event = 'engine_exit'; engine = 'service'; exit_code = 1603},
    @{event = 'action_end'; action = 'InstallFiles'; return_value = '8 | arbitrary text'},
    @{event = 'engine_exit'; engine = 'client'; exit_code = -1},
    @{event = 'engine_exit'; engine = 'client'; exit_code = $true}
)
$outcome = ConvertTo-P4kxMsiSummaryActivity $receipt $revision $run $attempt $target 8
if ($outcome -cnotmatch 'MSI rollback, InstallFinalize return 3, service exit 1603\z' -or
    $outcome -cmatch 'InstallFiles|client|arbitrary text') {
    throw 'The summary failed to retain the last valid action and exit or accepted an invalid return code.'
}
$engine.events = @(
    @{event = 'action_end'; action = 'InstallValidate'; return_value = 1},
    @{event = 'action_start'; action = 'InstallExecute'},
    @{event = 'script_action_registered'; action = 'P4kxPathRollback'}
)
$outcome = ConvertTo-P4kxMsiSummaryActivity $receipt $revision $run $attempt $target 8
if ($outcome -cnotmatch 'MSI rollback, InstallExecute start, P4kxPathRollback registered\z' -or
    $outcome -cmatch 'rollback action reached|InstallValidate') {
    throw 'The summary must preserve the engine boundary separately from the helper registration.'
}
$engine.events = @(
    @{event = 'action_end'; action = 'P4kxPathCommit'; return_value = 1},
    @{event = 'action_start'; action = 'InstallFinalize'}
)
$outcome = ConvertTo-P4kxMsiSummaryActivity $receipt $revision $run $attempt $target 8
if ($outcome -cnotmatch 'MSI rollback, InstallFinalize start, P4kxPathCommit sequence return 1\z' -or
    $outcome -cmatch 'action reached|client exit|service exit') {
    throw 'The summary must distinguish a helper sequence return from execution.'
}
$engine.events = @(
    @{event = 'action_start'; action = 'InstallFinalize'},
    @{event = 'script_action_start'; action = 'InstallFiles'},
    @{event = 'script_action_start'; action = 'P4kxPathRollback'},
    @{event = 'script_action_registered'; action = 'P4kxPathRollback'},
    @{event = 'script_action_start'; action = 'PrivateAction'}
)
$outcome = ConvertTo-P4kxMsiSummaryActivity $receipt $revision $run $attempt $target 8
if ($outcome -cnotmatch 'MSI rollback, InstallFinalize start, P4kxPathRollback script entry, P4kxPathRollback registered\z' -or
    $outcome -cmatch 'rollback action reached|PrivateAction') {
    throw 'The summary must retain the script entry separately from sequence and helper execution evidence.'
}
$engine.events = @(@{event = 'custom_action_reported_error'; action = 'P4kxPathRollback'; reported_error_code = 42})
$outcome = ConvertTo-P4kxMsiSummaryActivity $receipt $revision $run $attempt $target 8
if ($outcome -cnotmatch 'MSI rollback, P4kxPathRollback error 42\z') { throw 'The numeric MSI action error is missing.' }

foreach ($name in 'P4kxPathNotifyCommit', 'P4kxPathNotifyRollback') {
    $events = $engine.events + @(
        @{event = 'custom_action_reported_error'; action = $name; reported_error_code = 1460},
        @{event = 'custom_action_reported_error'; action = $name; reported_error_code = 'private'}
    )
    $note = @{event = 'custom_action_error_note'; action = $name; installer_message_code = 1722}
    foreach ($ordered in $false, $true) {
        $summary = (Format-P4kxMsiSummaryEvents $events -InOrder:$ordered) -join ', '
        if ($summary -cne "P4kxPathRollback error 42, $name error 1460 (non-blocking)") {
            throw 'Notification warnings must preserve the checked failure and exclude invalid codes.'
        }
    }
    if (((Format-P4kxMsiSummaryEvents ($events + @($note))) -join ', ') -cne $summary) {
        throw 'An installer message must not replace the notification exit code.'
    }
}

$engine.status = 'unreadable'
$outcome = ConvertTo-P4kxMsiSummaryActivity $receipt $revision $run $attempt $target 8
if ($outcome -cnotmatch 'MSI rollback, engine evidence unreadable\z' -or $outcome -cmatch 'P4kxPathRollback') {
    throw 'Unreadable engine evidence must report its status and exclude event content.'
}
$receipt.activity_status = 'timed-out'
$outcome = ConvertTo-P4kxMsiSummaryActivity $receipt $revision $run $attempt $target 8
if ($outcome -cnotmatch 'activity evidence timed-out\z' -or $outcome -cmatch 'MSI rollback|msiexec/wait') {
    throw 'Timed-out activity evidence must show its status and exclude stale observations.'
}
$receipt.activity_status = 'observed'

$journal = $receipt.activity.journal
$recordedStart = [DateTimeOffset]::Parse('2026-12-01T04:05:05.001Z').ToUnixTimeMilliseconds()
$waitEventTime = $recordedStart + 10
$journal.last_event = @{phase = 'msiexec/post-capture'; status = 'begin'; sequence = 3; utc_ms = $waitEventTime}
$journal.recent = @(
    @{id = 4; phase = 'msiexec/wait'; status = 'end'; utc_ms = $waitEventTime;
      native_client = @{pid = 4268; started_utc_ms = $recordedStart; exit_code = -1073741510}},
    @{id = 5; phase = 'msiexec/post-capture'; status = 'begin'},
    @{id = 6; phase = 'msiexec/terminate'; status = 'error'; parent = 2}
)
$client = Get-P4kxMsiSummaryRow AMD64 $target $revision $run $attempt $url $jobs $artifacts { $receipt }
if ($client -cnotmatch 'worker event 3 msiexec/post-capture/begin' -or
    $client -cnotmatch 'client PID 4268 wait end, client started 2026-12-01 04:05:05.001 UTC, client exit -1073741510' -or
    $client -cmatch 'client termination') {
    throw 'The post-capture summary lost the exact native client identity or displayed unrelated termination.'
}
$journal.recent = @(
    @{id = 4; phase = 'msiexec/wait'; status = 'begin'; utc_ms = $waitEventTime;
      native_client = @{pid = 4268; started_utc_ms = $recordedStart; exit_code = $null}},
    @{id = 5; phase = 'msiexec/terminate'; status = 'error'; parent = 4},
    @{id = 4; phase = 'msiexec/wait'; status = 'error'; utc_ms = $waitEventTime;
      native_client = @{pid = 4268; started_utc_ms = $recordedStart; exit_code = $null}},
    @{id = 8; phase = 'msiexec/wait'; status = 'end'; utc_ms = $waitEventTime;
      native_client = @{pid = 'P4KX [raw text]'; started_utc_ms = $recordedStart; exit_code = $true}}
)
$client = ConvertTo-P4kxMsiSummaryActivity $receipt $revision $run $attempt $target 8
if ($client -cnotmatch 'client PID 4268 wait error, client started 2026-12-01 04:05:05.001 UTC, client termination error' -or
    $client -cmatch 'raw text|client exit|4268 wait end') {
    throw 'Native client timeout or termination status was lost or invalid client content reached the summary.'
}
$journal.Remove('recent')

$activeClient = @{pid = 4268; started_utc_ms = $recordedStart; exit_code = $null}
$activeWait = @{id = 4; phase = 'msiexec/wait'; status = 'begin'; utc_ms = $waitEventTime; native_client = $activeClient}
$journal.recent = @($activeWait)
$receipt.activity.native_client_sample = @{pid = 4268; started_utc_ms = $recordedStart; state = 'running'; cpu_ms = 80}
$previous = $receipt.Clone()
$previous.sequence = 5
$previous.observed_utc = '2026-12-01T04:05:05.601Z'
$previous.activity = $receipt.activity.Clone()
$previous.activity.native_client_sample = $receipt.activity.native_client_sample.Clone()
$previous.activity.native_client_sample.cpu_ms = 30
$sampled = Get-P4kxMsiSummaryRow AMD64 $target $revision $run $attempt $url $jobs $artifacts {
    param($Artifact)
    if ($Artifact.id -eq 202) { return $receipt }
    if ($Artifact.id -eq 201) { return $previous }
    throw 'The summary read an unrelated native client sample.'
}
if ($sampled -cnotmatch 'client probe running, client CPU 80 ms' -or
    $sampled -cnotmatch 'client CPU advanced by 50 ms' -or
    $sampled -cnotmatch '\[Previous client sample\].*/artifacts/201\)') {
    throw 'The summary must report separately observed CPU progress for the same native process.'
}
$previous.activity.native_client_sample.started_utc_ms = $recordedStart - 1
$stale = Get-P4kxMsiSummaryRow AMD64 $target $revision $run $attempt $url $jobs $artifacts {
    param($Artifact)
    if ($Artifact.id -eq 202) { return $receipt }
    return $previous
}
if ($stale -cmatch 'CPU advanced|Previous client sample') { throw 'A foreign process supplied the client CPU comparison.' }
$receipt.activity.native_client_sample.cpu_ms = 'RAW-CPU-CONTENT'
$untrusted = ConvertTo-P4kxMsiSummaryActivity $receipt $revision $run $attempt $target 8
if ($untrusted -cmatch 'client probe|client CPU|RAW-CPU-CONTENT') { throw 'Unapproved process sample data reached the summary.' }
$receipt.activity.Remove('native_client_sample')
$journal.Remove('recent')

foreach ($scope in 'historical-upgrade', 'installed', 'repaired', 'rollback-restored', 'upgraded', 'native-replacement') {
    foreach ($command in 'cli/version', 'cli/help', 'cli/list', 'cli/extract', 'cli/convert', 'mcp/help') {
        $leaves = @('process-wait', 'output-eof')
        if ($command -ceq 'cli/convert') { $leaves += 'xml-validate' }
        foreach ($leaf in $leaves) {
            $phase = "runtime/$scope/$command/$leaf"
            foreach ($status in 'begin', 'end', 'error') {
                if ((Format-P4kxMsiSummaryJournalEvent @{phase=$phase; status=$status}) -cne "$phase/$status") {
                    throw "An approved installed command boundary was omitted from the summary ($phase)."
                }
            }
        }
        $group, $verb = $command.Split('/')
        $label = $group.ToUpperInvariant() + ' ' + $verb
        $wait = @{id=4; phase="runtime/$scope/$command/process-wait"; status='end'; utc_ms=$waitEventTime;
            native_client=@{pid=5192; started_utc_ms=$recordedStart; exit_code=37}}
        if (((Format-P4kxMsiSummaryClient @($wait)) -join ', ') -cnotmatch "$label PID 5192 wait end, $label started .+, $label exit 37") {
            throw "Missing or misattributed installed command identity ($command)."
        }
        $wait.native_client.started_utc_ms = $null
        if (Format-P4kxMsiSummaryClient @($wait)) { throw "An unbound $command identity reached the summary." }
    }
}
$convertPhase = 'runtime/repaired/cli/convert/process-wait'
$convertWait = @{id=4; phase=$convertPhase; status='end'; utc_ms=$waitEventTime;
    native_client=@{pid=5192; started_utc_ms=$recordedStart; exit_code=[int]::MinValue}}
$journal.last_event = @{phase='runtime/repaired/cli/convert/output-eof'; status='begin'; sequence=3; utc_ms=$waitEventTime}
$journal.recent = @($convertWait, @{phase='msiexec/terminate'; status='error'; parent=4})
$trace = Get-P4kxMsiSummaryRow AMD64 $target $revision $run $attempt $url $jobs $artifacts { $receipt }
if ($trace -cnotmatch 'worker event 3 runtime/repaired/cli/convert/output-eof/begin' -or
    $trace -cnotmatch 'CLI convert PID 5192 wait end, CLI convert started 2026-12-01 04:05:05.001 UTC, CLI convert exit -2147483648' -or
    $trace -cmatch 'client (PID|termination)|CLI convert termination') {
    throw 'The verified installed conversion identity or exact exit was lost or mislabeled as MSI.'
}
$convertWait.status = 'error'
$convertWait.native_client.exit_code = $null
$trace = ConvertTo-P4kxMsiSummaryActivity $receipt $revision $run $attempt $target 8
if ($trace -cnotmatch 'CLI convert PID 5192 wait error' -or $trace -cmatch 'client (PID|exit)|CLI convert exit') {
    throw 'A conversion wait error must leave its exit unobserved.'
}
foreach ($case in @(
    @{phase=$convertPhase; status='begin'; started=$null; exit=$null},
    @{phase=$convertPhase; status='end'; started=$recordedStart; exit=$null},
    @{phase=$convertPhase; status='end'; started=$recordedStart; exit=2147483648L},
    @{phase=$convertPhase; status='error'; started=$recordedStart; exit=0},
    @{phase=$convertPhase; status='begin'; started=$waitEventTime + 1; exit=$null},
    @{phase='runtime/foreign/cli/convert/process-wait'; status='end'; started=$recordedStart; exit=0},
    @{phase='runtime/repaired/mcp/start/process-wait'; status='end'; started=$recordedStart; exit=0},
    @{phase='runtime/repaired/cli/convert/xml-validate'; status='end'; started=$recordedStart; exit=0}
)) {
    $unapprovedWait = @{id=4; phase=$case.phase; status=$case.status; utc_ms=$waitEventTime;
        native_client=@{pid=5192; started_utc_ms=$case.started; exit_code=$case.exit}}
    if (Format-P4kxMsiSummaryClient @($unapprovedWait)) { throw 'An unapproved command process observation reached the summary.' }
}
foreach ($phase in 'runtime/foreign/cli/convert/process-wait', 'runtime/repaired/mcp/start/process-wait',
    'runtime/repaired/cli/extract/xml-validate', 'runtime/repaired/mcp/help/xml-validate', 'runtime/repaired/cli/convert/process-wait/private') {
    if (Format-P4kxMsiSummaryJournalEvent @{phase=$phase; status='begin'}) {
        throw 'An unapproved command boundary reached the summary.'
    }
}
$convertWait.status = 'begin'
$journal.recent = @($convertWait)
$receipt.activity.native_client_sample = @{pid=5192; started_utc_ms=$recordedStart; state='running'; cpu_ms=80}
$previous.activity.native_client_sample = $receipt.activity.native_client_sample.Clone()
$previous.activity.native_client_sample.cpu_ms = 30
$previous.activity.journal = $journal.Clone()
$readConvertActivity = {
    param($Artifact)
    if ($Artifact.id -eq 202) { return $receipt }
    return $previous
}
$trace = Get-P4kxMsiSummaryRow AMD64 $target $revision $run $attempt $url $jobs $artifacts $readConvertActivity
if ($trace -cnotmatch 'CLI convert probe running, CLI convert CPU 80 ms' -or
    $trace -cnotmatch 'CLI convert CPU advanced by 50 ms' -or
    $trace -cnotmatch '\[Previous CLI convert sample\].*/artifacts/201\)' -or $trace -cmatch 'client (probe|CPU)') {
    throw 'The exact conversion process lost its probe or CPU progression.'
}
$previous.activity.journal.recent = @($convertWait + @{ignored=$true})
foreach ($otherPhase in 'msiexec/wait', 'runtime/installed/cli/convert/process-wait') {
    $previous.activity.journal.recent[0].phase = $otherPhase
    $trace = Get-P4kxMsiSummaryRow AMD64 $target $revision $run $attempt $url $jobs $artifacts $readConvertActivity
    if ($trace -cmatch 'CPU advanced|Previous .*sample') { throw 'A process from another phase supplied the conversion CPU comparison.' }
}
$receipt.activity.Remove('native_client_sample')
$journal.Remove('recent')

$receipt.reason = 'UNSTRUCTURED-PUBLISH-REASON'
$receipt.finish_launch_activity.last.stage = 'UNSTRUCTURED-LAUNCH-PHASE'
$receipt.activity.journal.last_event.phase = @('msiexec/wait', 'UNSTRUCTURED-JOURNAL-PHASE')
$receipt.activity.engine.operation = 'UNSTRUCTURED-MSI-OPERATION'
$display = ConvertTo-P4kxMsiSummaryActivity $receipt $revision $run $attempt $target 8
if ($display -cne '2026-12-01 04:05:06 UTC, request bound, relay active') { throw 'Unapproved MSI activity fields reached the summary.' }

$misbound = ConvertTo-P4kxMsiSummaryActivity $receipt $revision $run 1 $target 8
if ($misbound) { throw 'The summary accepted a receipt from the wrong attempt.' }
$misbound = ConvertTo-P4kxMsiSummaryActivity $receipt $revision $run $attempt $target 9
if ($misbound) { throw 'The summary accepted a receipt from the wrong immutable artifact sequence.' }
$receipt.native_completion_unproven = $false
$assertsCompletion = ConvertTo-P4kxMsiSummaryActivity $receipt $revision $run $attempt $target 8
if ($assertsCompletion) { throw 'The diagnostic summary accepted a claim of native completion.' }

$producerJob = @{
    name = "Native Windows packages / Build native Windows ($target)"
    run_id = [long]$run; run_attempt = 2; id = 102L; status = 'completed'; conclusion = 'cancelled'
    steps = @(
        @{number = 9; name = 'Build all shipped native release applications'; status = 'in_progress'; conclusion = $null}
        @{number = 10; name = 'Publish native application build progress'; status = 'completed'; conclusion = 'skipped'}
    )
}
$producerArtifacts = @(
    (New-Artifact 214 "windows-build-diagnostics-123-2-$target-admission"),
    (New-Artifact 215 "windows-build-diagnostics-123-1-$target-progress"),
    (New-Artifact 216 "windows-build-diagnostics-123-2-$target-progress" 999)
)
$producer = Get-P4kxWindowsBuildSummaryRow AMD64 $target $run $attempt $url ($jobs + @($producerJob)) $producerArtifacts
if ($producer -cnotmatch '\[cancelled\].*/job/102\)' -or $producer -cnotmatch 'Cargo application build \(in_progress\)' -or
    $producer -cnotmatch '\[Admission\].*/artifacts/214\)' -or $producer -cmatch '/artifacts/(215|216)\)') {
    throw 'The producer summary must identify the blocked build and link only the original admission receipt.'
}
$producerArtifacts += New-Artifact 217 "windows-build-diagnostics-123-2-$target-progress"
$producer = Get-P4kxWindowsBuildSummaryRow AMD64 $target $run $attempt $url @($producerJob) $producerArtifacts
if ($producer -cnotmatch '\[Progress\].*/artifacts/217\)') { throw 'The producer summary did not link the current build progress.' }

function New-RelayStatusZip {
    param([string]$Wire, [string[]]$Names = @('relay-status.json', 'checkpoints/01/checkpoint.json'), $Entries)

    $memory = [IO.MemoryStream]::new()
    $archive = [IO.Compression.ZipArchive]::new($memory, [IO.Compression.ZipArchiveMode]::Create, $true)
    try {
        if ($Entries) { $Names = @($Entries.Keys) }
        foreach ($name in $Names) {
            $text = if ($Entries) { $Entries[$name] } else { $Wire }
            $bytes = [Text.Encoding]::UTF8.GetBytes($text)
            $entry = $archive.CreateEntry($name)
            $stream = $entry.Open()
            try { $stream.Write($bytes, 0, $bytes.Length) }
            finally { $stream.Dispose() }
        }
        $archive.Dispose()
        return ,$memory.ToArray()
    } finally {
        $archive.Dispose()
        $memory.Dispose()
    }
}

$relayStatus = @{
    schema = 1; role = 'native-msi-relay-status'; revision = $revision; run = $run; attempt = $attempt
    target = $target; phase = 'publish-returned'; publish_attempt = 3; last_result = 'timed-out'
    failed_uploads = 2; request_status = 'bound'; observed_utc = '2026-12-01T04:04:59.821Z'
    diagnostic_only = $true; native_completion_unproven = $true; mutation_authority = $false
}
$relayWire = $relayStatus | ConvertTo-Json -Compress
$checkpoint = @{
    schema = 1; role = 'native-msi-observer-checkpoint'; revision = $revision; run = $run; attempt = $attempt
    target = $target; mode = 'Lifecycle'; sequence = 3; request_sha256 = 'f' * 64
    observed_utc = '2026-12-01T04:05:06.789Z'; mutation_authority = $false
    completed_success = $false; native_completion_unproven = $true
    journal = @{present = $true; complete = $true; events = 46; active = @('worker', 'runtime/installed')
        terminal = $null; last_event = @{phase = 'runtime/installed'; status = 'begin'; sequence = 46
            utc_ms = [DateTimeOffset]::Parse('2026-12-01T04:05:06.120Z').ToUnixTimeMilliseconds()}}
}
$entries = [ordered]@{'relay-status.json' = $relayWire
    'checkpoints/03/checkpoint.json' = ($checkpoint | ConvertTo-Json -Depth 6 -Compress)}
$validZip = New-RelayStatusZip $relayWire -Entries $entries
$preFinish = ConvertFrom-P4kxMsiSummaryPreFinishArchive $validZip
$relay = $preFinish.relay
$displayCheckpoint = 'Pre-Finish checkpoint 03, 2026-12-01 04:05:06.120 UTC, runtime/installed/begin'
if ((ConvertTo-P4kxMsiSummaryCheckpoint $preFinish.checkpoints[0].record $revision $run $attempt $target 3).text -cne $displayCheckpoint) {
    throw 'The verified pre-Finish checkpoint lost the original event time or phase.'
}
$inconsistentJournal = $checkpoint.journal.Clone()
$inconsistentJournal.events = 47
$unapprovedJournal = $checkpoint.journal.Clone()
$unapprovedJournal.last_event = $checkpoint.journal.last_event.Clone()
$unapprovedJournal.last_event.phase = 'RAW-PRIVATE-PHASE'
foreach ($foreign in @(
    @{revision = 'b' * 40}, @{run = '999'}, @{attempt = '1'}, @{target = 'aarch64-pc-windows-msvc'},
    @{sequence = 2}, @{completed_success = $true}, @{request_sha256 = 'invalid'},
    @{journal = $inconsistentJournal}, @{journal = $unapprovedJournal}
)) {
    $modified = $checkpoint.Clone()
    foreach ($key in $foreign.Keys) { $modified[$key] = $foreign[$key] }
    if (ConvertTo-P4kxMsiSummaryCheckpoint $modified $revision $run $attempt $target 3) {
        throw 'A malformed, foreign, or unapproved pre-Finish checkpoint was displayed.'
    }
}
$displayRelay = 'Pre-Finish relay 2026-12-01 04:04:59 UTC, publish-returned, request bound, last upload timed-out, 2/3 failed'
if ((ConvertTo-P4kxMsiSummaryRelayStatus $relay $revision $run $attempt $target) -cne $displayRelay) {
    throw 'The verified pre-Finish relay status lost its exact typed diagnostic.'
}
foreach ($invalid in @(
    @{revision = 'b' * 40}, @{run = '999'}, @{attempt = '1'}, @{target = 'aarch64-pc-windows-msvc'},
    @{observed_utc = '2026-12-50T04:04:59.821Z'}, @{publish_attempt = 225}, @{failed_uploads = 4},
    @{last_result = '| unsupported'}, @{request_status = @('bound', 'unknown')}, @{phase = 'InstallDone'},
    @{mutation_authority = $true}, @{native_completion_unproven = $false}, @{free_text = 'unexpected'}
)) {
    $modified = $relayStatus.Clone()
    foreach ($key in $invalid.Keys) { $modified[$key] = $invalid[$key] }
    if (ConvertTo-P4kxMsiSummaryRelayStatus $modified $revision $run $attempt $target) {
        throw 'An invalid or foreign pre-Finish relay status was displayed.'
    }
}
foreach ($badZip in @(
    (New-RelayStatusZip $relayWire @('nested/relay-status.json')),
    (New-RelayStatusZip $relayWire @('relay-status.json', 'relay-status.json')),
    (New-RelayStatusZip ('x' * 2049)), (New-RelayStatusZip '{'),
    ([byte[]]::new(1)), ([byte[]]::new(64KB + 1))
)) {
    if ((ConvertFrom-P4kxMsiSummaryPreFinishArchive $badZip).relay) {
        throw 'A malformed, ambiguous or oversized pre-Finish archive supplied an observation.'
    }
}
$relayReads = [Collections.Generic.List[long]]::new()
$relayRow = Get-P4kxMsiSummaryRow AMD64 $target $revision $run $attempt $url @($cancelledJob) $artifacts {
    return
} {
    param($Artifact)
    $relayReads.Add($Artifact.id)
    return $preFinish
}
if (($relayReads -join ',') -cne '206' -or !$relayRow.Contains($displayRelay) -or !$relayRow.Contains($displayCheckpoint) -or
    $relayRow -cnotmatch 'No final evidence' -or $relayRow -cnotmatch '\[Pre-Finish evidence\].*/artifacts/206\)') {
    throw 'A cancelled native run without activity must show its exact pre-Finish relay status and unavailable terminal evidence.'
}

$prior = $checkpoint.Clone()
$prior.sequence = 2
$entries['checkpoints/03/checkpoint.json'] = '{'
$entries['checkpoints/02/checkpoint.json'] = $prior | ConvertTo-Json -Depth 6 -Compress
$older = ConvertFrom-P4kxMsiSummaryPreFinishArchive (New-RelayStatusZip $relayWire -Entries $entries)
$olderObservation = @(Get-P4kxMsiSummaryPreFinishObservations $older $revision $run $attempt $target)
if ($olderObservation.Count -ne 2 -or $olderObservation[1].text -cnotmatch '^Pre-Finish checkpoint 02, .*runtime/installed/begin\z') {
    throw 'An unreadable latest checkpoint must preserve the already validated relay status and allow the prior exact checkpoint.'
}

$guiLaunch = @{phase='runtime/rollback-restored/gui/launched'; status='end'}
if ((Format-P4kxMsiSummaryJournalEvent $guiLaunch) -cne 'runtime/rollback-restored/gui/launched/end') {
    throw 'The verified GUI launch completion is missing from the summary.'
}

foreach ($phase in 'raw/absent', 'raw/expand-leading', 'path-client/install', 'path-client/uninstall') {
    if ((Format-P4kxMsiSummaryJournalEvent @{phase=$phase; status='begin'}) -cne "$phase/begin") {
        throw 'The summary dropped an approved PATH operation.'
    }
}
foreach ($phase in 'raw/private-path', 'path-client/private-path') {
    if (Format-P4kxMsiSummaryJournalEvent @{phase=$phase; status='begin'}) {
        throw 'The summary accepted an unapproved PATH operation.'
    }
}

foreach ($phase in 'rollback-prepare/payload-hashes', 'rollback-prepare/probe-database') {
    foreach ($status in 'begin', 'end', 'error') {
        if ((Format-P4kxMsiSummaryJournalEvent @{phase=$phase; status=$status}) -cne "$phase/$status") {
            throw 'The verified rollback preparation boundary is missing from the summary.'
        }
    }
}
if ($null -ne (Format-P4kxMsiSummaryJournalEvent @{phase='rollback-prepare/private-path'; status='begin'})) {
    throw 'The summary accepted an unapproved rollback preparation name.'
}

& (Join-Path $PSScriptRoot 'test-windows-msi-summary-download.ps1')
& (Join-Path $PSScriptRoot 'test-windows-msi-summary-activity.ps1')
& (Join-Path $PSScriptRoot 'test-windows-msi-summary-wait.ps1')
& (Join-Path $PSScriptRoot 'test-windows-msi-summary-terminal-control.ps1')
