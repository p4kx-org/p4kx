. (Join-Path $PSScriptRoot 'windows-job-summary.ps1')
. (Join-Path $PSScriptRoot 'windows-msi-summary-relay.ps1')
. (Join-Path $PSScriptRoot 'windows-msi-summary-installed-runtime.ps1')

function Get-P4kxMsiSummaryApiPages {
    param([string]$Path)

    $response = gh api --method GET --paginate --slurp $Path 2>$null
    if ($LASTEXITCODE -ne 0) { throw 'GitHub Actions metadata is unavailable.' }
    return ($response | ConvertFrom-Json -AsHashtable -DateKind String)
}

function Read-P4kxMsiSummaryArtifactBytes {
    param([string]$Repository, $Artifact, [int]$MaximumBytes)

    if (!(Test-P4kxMsiSummaryNumber $Artifact.size_in_bytes $MaximumBytes 1) -or
        $Artifact.digest -isnot [string] -or $Artifact.digest -cnotmatch '^sha256:[0-9a-f]{64}\z') {
        return
    }

    $deadline = [Threading.CancellationTokenSource]::new([TimeSpan]::FromSeconds(8))
    $client = [Net.Http.HttpClient]::new()
    $response = $null
    $stream = $null
    $sha256 = [Security.Cryptography.SHA256]::Create()
    try {
        $client.DefaultRequestHeaders.Authorization = [Net.Http.Headers.AuthenticationHeaderValue]::new('Bearer', $env:GH_TOKEN)
        $client.DefaultRequestHeaders.UserAgent.ParseAdd('p4kx-msi-summary')
        $uri = "https://api.github.com/repos/$Repository/actions/artifacts/$($Artifact.id)/zip"
        $response = $client.GetAsync($uri, [Net.Http.HttpCompletionOption]::ResponseHeadersRead, $deadline.Token).GetAwaiter().GetResult()
        if (!$response.IsSuccessStatusCode) { return }
        $stream = $response.Content.ReadAsStreamAsync($deadline.Token).GetAwaiter().GetResult()
        $bytes = [byte[]]::new([int]$Artifact.size_in_bytes)
        $length = 0
        while ($length -lt $bytes.Length) {
            $read = $stream.ReadAsync($bytes, $length, $bytes.Length - $length, $deadline.Token).GetAwaiter().GetResult()
            if ($read -eq 0) { break }
            $length += $read
        }
        $extra = [byte[]]::new(1)
        if ($length -ne $Artifact.size_in_bytes -or
            $stream.ReadAsync($extra, 0, 1, $deadline.Token).GetAwaiter().GetResult() -ne 0 -or
            [Convert]::ToHexString($sha256.ComputeHash($bytes, 0, $length)) -ine $Artifact.digest.Substring(7)) { return }
        return ,$bytes
    } catch {
        return
    } finally {
        if ($stream) { $stream.Dispose() }
        if ($response) { $response.Dispose() }
        $sha256.Dispose()
        $client.Dispose()
        $deadline.Dispose()
    }
}

function Read-P4kxMsiSummaryRecord {
    param([string]$Repository, $Artifact, [int]$MaximumBytes)

    $bytes = Read-P4kxMsiSummaryArtifactBytes $Repository $Artifact $MaximumBytes
    if ($null -eq $bytes) { return }
    try {
        $utf8 = [Text.UTF8Encoding]::new($false, $true)
        return ($utf8.GetString($bytes) | ConvertFrom-Json -AsHashtable -DateKind String -ErrorAction Stop)
    } catch {
        return
    }
}

function Test-P4kxMsiSummaryNumber {
    param($Value, [long]$Maximum = 4294967295L, [long]$Minimum = 0)
    return ($Value -is [int] -or $Value -is [long]) -and $Value -ge $Minimum -and $Value -le $Maximum
}

function Format-P4kxMsiSummaryAction {
    param($Event, [string[]]$Actions, [string[]]$Helpers)

    if ($Event.action -isnot [string] -or $Event.action -cnotin $Actions) { return }
    $action = $Event.action
    switch -CaseSensitive ($Event.event) {
        'action_start' {
            if ($action -cin $Helpers) { return "$action sequence start" }
            return "$action start"
        }
        'action_end' {
            if (Test-P4kxMsiSummaryNumber $Event.return_value 8) {
                if ($action -cin $Helpers) { return "$action sequence return $($Event.return_value)" }
                return "$action return $($Event.return_value)"
            }
        }
        'custom_action_reported_error' {
            if ($action -cin $Helpers -and (Test-P4kxMsiSummaryNumber $Event.reported_error_code)) {
                return "$action error $($Event.reported_error_code)"
            }
        }
        'custom_action_error_note' {
            if ($action -cin $Helpers -and (Test-P4kxMsiSummaryNumber $Event.installer_message_code) -and
                $Event.installer_message_code -in @(1721, 1722)) {
                return "$action installer message $($Event.installer_message_code)"
            }
        }
        'script_action_start' { return "$action script entry" }
        'script_action_registered' { if ($action -cin $Helpers) { return "$action registered" } }
        'deferred_action_reached' { if ($action -cin $Helpers) { return "$action deferred action reached" } }
        'rollback_action_reached' { if ($action -cin $Helpers) { return "$action rollback action reached" } }
    }
}

function Format-P4kxMsiSummaryEngine {
    param($Engine)

    $operation = $Engine.operation
    if ($operation -isnot [string] -or $operation -cnotin @(
            'legacy-calibration-install', 'legacy-calibration-uninstall', 'previous-install', 'rename-upgrade',
            'historical-uninstall', 'install', 'feature-noop', 'rollback-disabled', 'repair', 'rollback',
            'upgrade', 'downgrade-blocked', 'uninstall', 'wrong-cpu-rejected', 'amd64-compatibility-install',
            'same-version-native-replacement', 'same-version-amd64-replacement', 'replacement-uninstall')) { return }

    "MSI $operation"
    if ($Engine.status -is [string] -and $Engine.status -cin @('missing', 'unreadable', 'redirected')) {
        "engine evidence $($Engine.status)"
        return
    }
    if ($Engine.status -isnot [string] -or $Engine.status -cne 'observed' -or
        $Engine.events -isnot [array] -or $Engine.events.Length -gt 16) { return }

    $helpers = @(
        'P4kxPathReserve', 'P4kxPathSealEnsure', 'P4kxPathSealRemove', 'P4kxPathCancelNoop', 'P4kxPathErrorCleanup',
        'P4kxPathCancelCleanup', 'P4kxPathPrepare', 'P4kxPathApply', 'P4kxPathRollback', 'P4kxPathCommit', 'P4kxRollbackProbe'
    )
    $actions = $helpers + @(
        'INSTALL', 'FindRelatedProducts', 'AppSearch', 'LaunchConditions', 'CostInitialize', 'FileCost', 'CostFinalize',
        'InstallValidate', 'InstallInitialize', 'InstallExecute', 'InstallExecuteAgain', 'InstallFinalize',
        'ProcessComponents', 'InstallFiles', 'RemoveFiles', 'RemoveExistingProducts', 'PublishProduct', 'RegisterProduct',
        'UnpublishFeatures', 'WriteRegistryValues', 'RemoveRegistryValues', 'CreateShortcuts', 'RemoveShortcuts',
        'ScheduleReboot', 'Rollback', 'P4kxRequireRollback', 'P4kxPathRequireBinding', 'P4kxClearCapturedBinding',
        'P4kxClearUpgradeDetected', 'P4kxClearDowngradeDetected', 'P4kxResetBindingSearch', 'P4kxCaptureBinding', 'P4kxClearBindingSearch'
    )
    $action = $null
    $scriptAction = $null
    $helperAction = $null
    $failure = $null
    $engineExit = $null
    foreach ($event in $Engine.events) {
        if ($event -isnot [Collections.IDictionary] -or $event.event -isnot [string]) { continue }
        if ($event.event -ceq 'engine_exit') {
            if ($event.engine -is [string] -and $event.engine -cin @('client', 'service') -and
                (Test-P4kxMsiSummaryNumber $event.exit_code)) { $engineExit = "$($event.engine) exit $($event.exit_code)" }
        } elseif ($event.event -ceq 'rollback_reported_error') {
            if (Test-P4kxMsiSummaryNumber $event.reported_error_code) { $failure = "rollback error $($event.reported_error_code)" }
        } else {
            $description = Format-P4kxMsiSummaryAction $event $actions $helpers
            if ($description) {
                if ($event.event -ceq 'script_action_start') { $scriptAction = $description }
                elseif ($event.action -cin $helpers) { $helperAction = $description }
                else { $action = $description }
                if ($event.event -cin @('custom_action_reported_error', 'custom_action_error_note')) { $failure = $description }
            }
        }
    }
    if ($action) { $action }
    if ($scriptAction) { $scriptAction }
    if ($helperAction) { $helperAction }
    if ($failure -and $failure -cne $helperAction) { $failure }
    if ($engineExit) { $engineExit }
}

function ConvertFrom-P4kxMsiSummaryUtc {
    param($Value)

    if ($Value -isnot [string] -or $Value -cnotmatch '^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(\.\d{1,7})?(Z|\+00:00)\z') { return }
    $timestamp = [DateTimeOffset]::MinValue
    if ([DateTimeOffset]::TryParse($Value, [Globalization.CultureInfo]::InvariantCulture,
            [Globalization.DateTimeStyles]::None, [ref]$timestamp)) { return $timestamp }
}

function Format-P4kxMsiSummaryJournalEvent {
    param($Event)

    $runtimeScope = '(historical-upgrade|installed|repaired|rollback-restored|upgraded|native-replacement)'
    $cli = 'cli(/((version|help|list|extract)(/launched)?|convert(/(launched|process-wait|output-eof|xml-validate))?))?'
    $mcp = 'mcp(/((help|start)(/launched)?|initialize|initialized|list-tools|read-entry|write-receipt|close-input|shutdown))?'
    $runtimeCheck = '(inventory(/(setup|runtime-dlls|distribution|binaries))?|' + $cli + '|' + $mcp + '|gui(/launched)?|receipt|profile)'
    $runtime = '^runtime/' + $runtimeScope + '(/' + $runtimeCheck + ')?\z'
    $msiexec = '^msiexec/(pre-capture|start|wait|terminate|post-capture)\z'
    $namedPhases = @(
        'preamble/imports', 'preamble/guards', 'preamble/resolve-inputs', 'preamble/current-metadata',
        'preamble/next-metadata', 'preamble/opposite-metadata', 'preamble/transport', 'preamble/helper-binding',
        'preamble/current-embedded-helper', 'preamble/next-embedded-helper', 'preamble/fixture-create',
        'preamble/original-path', 'preamble/original-raw', 'preamble/preconditions', 'preamble/historical-metadata',
        'rollback-prepare/payload-hashes', 'rollback-prepare/probe-database',
        'lifecycle/legacy-calibration-install', 'lifecycle/legacy-calibration-uninstall', 'lifecycle/previous-install',
        'lifecycle/rename-upgrade', 'lifecycle/historical-uninstall', 'lifecycle/install', 'lifecycle/feature-noop',
        'lifecycle/rollback-disabled', 'lifecycle/repair', 'lifecycle/rollback', 'lifecycle/upgrade',
        'lifecycle/downgrade-blocked', 'lifecycle/uninstall', 'lifecycle/wrong-cpu-rejected',
        'lifecycle/amd64-compatibility-install', 'lifecycle/same-version-native-replacement',
        'lifecycle/same-version-amd64-replacement', 'lifecycle/replacement-uninstall'
    )
    if ($Event.phase -is [string] -and ($Event.phase -cmatch $runtime -or
        $Event.phase -cmatch $msiexec -or
        $Event.phase -cin $namedPhases) -and
        $Event.status -is [string] -and $Event.status -cin @('begin', 'end', 'error')) {
        return $Event.phase + '/' + $Event.status
    }
}

function Get-P4kxMsiSummaryWaitLabel {
    param($Phase)

    if ($Phase -isnot [string]) { return }
    if ($Phase -ceq 'msiexec/wait') { return 'client' }
    if ($Phase.EndsWith('/cli/convert/process-wait', [StringComparison]::Ordinal) -and
        (Format-P4kxMsiSummaryJournalEvent @{phase=$Phase; status='begin'})) { return 'CLI convert' }
}

function ConvertTo-P4kxMsiSummaryActivity {
    param($Record, [string]$Revision, [string]$Run, [string]$Attempt, [string]$Target, [int]$Sequence)

    if ($null -eq $Record -or $Record.schema -ne 1 -or
        $Record.role -cne 'native-msi-lifecycle-diagnostic' -or
        $Record.revision -cne $Revision -or $Record.run -cne $Run -or
        $Record.attempt -cne $Attempt -or $Record.target -cne $Target -or
        $Record.sequence -ne $Sequence -or $Record.diagnostic_only -isnot [bool] -or
        !$Record.diagnostic_only -or $Record.native_completion_unproven -isnot [bool] -or
        !$Record.native_completion_unproven -or $Record.mutation_authority -isnot [bool] -or
        $Record.mutation_authority) {
        return
    }

    $timestamp = ConvertFrom-P4kxMsiSummaryUtc $Record.observed_utc
    if ($null -eq $timestamp) { return }
    $values = @($timestamp.UtcDateTime.ToString("yyyy-MM-dd HH:mm:ss 'UTC'", [Globalization.CultureInfo]::InvariantCulture))
    if ($Record.reason -is [string] -and $Record.reason -cin @('start', 'change', 'heartbeat')) { $values += $Record.reason }
    if ($Record.request_status -is [string] -and $Record.request_status -cin @('pending', 'bound', 'unreadable')) {
        $values += 'request ' + $Record.request_status
    }
    if ($Record.finish_relay_status -is [string] -and $Record.finish_relay_status -cin @('pending', 'active', 'finished', 'deadline', 'failed')) {
        $values += 'relay ' + $Record.finish_relay_status
    }

    $launch = $Record.finish_launch_activity
    if ($launch.status -ceq 'observed' -and
        $launch.last.stage -is [string] -and $launch.last.stage -cin @('finishLaunchBinding', 'finishLaunchProcess', 'finishLaunchReceipt') -and
        $launch.last.status -is [string] -and $launch.last.status -cin @('begin', 'end')) {
        $values += $launch.last.stage + '/' + $launch.last.status
    }

    $journal = $Record.activity.journal
    if ($Record.activity_status -is [string] -and $Record.activity_status -ceq 'observed' -and
        $journal.status -is [string] -and $journal.status -ceq 'observed') {
        $values += @(Format-P4kxMsiSummaryJournalEvent $journal.last_event)
        $values += @(Format-P4kxMsiSummaryClient $journal.recent)
        $sample = Get-P4kxMsiSummaryActiveClient $Record.activity
        if ($sample) {
            $values += "$($sample.label) probe $($sample.state)"
            if ($null -ne $sample.cpu_ms) { $values += "$($sample.label) CPU $($sample.cpu_ms) ms" }
        }
        $values += @(Format-P4kxMsiSummaryEngine $Record.activity.engine)
    } elseif ($Record.activity_status -ceq 'observed' -and $journal.status -is [string] -and
        $journal.status -cin @('missing', 'bounded', 'unreadable', 'invalid', 'unbound')) {
        $values += 'journal evidence ' + $journal.status
    } elseif ($Record.activity_status -is [string] -and $Record.activity_status -cin @('absent', 'unreadable', 'timed-out', 'oversized')) {
        $values += 'activity evidence ' + $Record.activity_status
    }

    return ($values -join ', ')
}

function Format-P4kxMsiSummaryClient {
    param($Events)

    if ($Events -isnot [array] -or $Events.Length -gt 32) { return }
    $wait = $null
    $waitLabel = $null
    $termination = $null
    foreach ($event in $Events) {
        if ($event -isnot [Collections.IDictionary] -or $event.phase -isnot [string] -or
            $event.status -isnot [string] -or $event.status -cnotin @('begin', 'end', 'error')) { continue }
        $label = Get-P4kxMsiSummaryWaitLabel $event.phase
        if ($label -and (Test-P4kxMsiSummaryClient $event)) {
            if ($event.id -ne $wait.id -or $event.phase -cne $wait.phase) { $termination = $null }
            $wait = $event
            $waitLabel = $label
        } elseif ($event.phase -ceq 'msiexec/terminate' -and $wait.phase -ceq 'msiexec/wait' -and
            (Test-P4kxMsiSummaryNumber $event.parent 2048 1) -and $event.parent -eq $wait.id) {
            $termination = $event.status
        }
    }
    if (!$wait) { return }
    $client = $wait.native_client
    "$waitLabel PID $($client.pid) wait $($wait.status)"
    if ($null -ne $client.started_utc_ms) {
        $started = [DateTimeOffset]::FromUnixTimeMilliseconds($client.started_utc_ms)
        "$waitLabel started " + $started.ToString("yyyy-MM-dd HH:mm:ss.fff 'UTC'", [Globalization.CultureInfo]::InvariantCulture)
    }
    if ($null -ne $client.exit_code) { "$waitLabel exit $($client.exit_code)" }
    if ($termination) { "client termination $termination" }
}

function Test-P4kxMsiSummaryClient {
    param($Event)

    $client = $Event.native_client
    $label = Get-P4kxMsiSummaryWaitLabel $Event.phase
    if (!$label -or $Event.status -isnot [string] -or $Event.status -cnotin @('begin', 'end', 'error') -or
        $client -isnot [Collections.IDictionary] -or $client.Count -ne 3 -or
        @($client.Keys | Where-Object { $_ -cnotin @('pid', 'started_utc_ms', 'exit_code') }).Count -gt 0 -or
        !(Test-P4kxMsiSummaryNumber $Event.id 2048 1) -or
        !(Test-P4kxMsiSummaryNumber $client.pid ([int]::MaxValue) 1)) { return $false }

    if (($label -ceq 'CLI convert' -or $null -ne $client.started_utc_ms) -and
        (!(Test-P4kxMsiSummaryNumber $Event.utc_ms ([DateTimeOffset]::MaxValue.ToUnixTimeMilliseconds()) 1) -or
        !(Test-P4kxMsiSummaryNumber $client.started_utc_ms $Event.utc_ms 1))) { return $false }

    if ($Event.status -cne 'end') { return $null -eq $client.exit_code }
    if ($label -ceq 'client' -and $null -eq $client.exit_code) { return $true }
    return Test-P4kxMsiSummaryNumber $client.exit_code ([int]::MaxValue) ([int]::MinValue)
}

function Get-P4kxMsiSummaryActiveClient {
    param($Activity)

    if ($Activity.journal.status -cne 'observed') { return }
    $events = $Activity.journal.recent
    $sample = $Activity.native_client_sample
    if ($sample -isnot [Collections.IDictionary] -or $sample.Count -ne 4 -or
        @($sample.Keys | Where-Object { $_ -cnotin @('pid', 'started_utc_ms', 'state', 'cpu_ms') }).Count -gt 0 -or
        $events -isnot [array] -or $events.Length -gt 32 -or
        $sample.state -isnot [string] -or $sample.state -cnotin @('running', 'exited', 'missing', 'identity-mismatch', 'unavailable', 'timed-out') -or
        !(Test-P4kxMsiSummaryNumber $sample.pid ([int]::MaxValue) 1) -or
        !(Test-P4kxMsiSummaryNumber $sample.started_utc_ms ([DateTimeOffset]::MaxValue.ToUnixTimeMilliseconds()) 1)) { return }
    if ($null -ne $sample.cpu_ms -and ($sample.state -cnotin @('running', 'exited') -or
        !(Test-P4kxMsiSummaryNumber $sample.cpu_ms 9007199254740991L))) { return }

    for ($index = $events.Length - 1; $index -ge 0; $index--) {
        $event = $events[$index]
        if ($event -isnot [Collections.IDictionary]) { continue }
        $label = Get-P4kxMsiSummaryWaitLabel $event.phase
        if (!$label) { continue }
        if ($event.status -ceq 'begin' -and (Test-P4kxMsiSummaryClient $event) -and
            $event.native_client.pid -eq $sample.pid -and
            $event.native_client.started_utc_ms -eq $sample.started_utc_ms) {
            return @{phase=$event.phase; label=$label; pid=$sample.pid; started_utc_ms=$sample.started_utc_ms;
                state=$sample.state; cpu_ms=$sample.cpu_ms}
        }
        return
    }
}

function Get-P4kxMsiSummaryRow {
    param([string]$Cpu, [string]$Target, [string]$Revision, [string]$Run, [string]$Attempt,
          [string]$RunUrl, $Jobs, $Artifacts, [scriptblock]$ReadActivity, [scriptblock]$ReadPreFinishEvidence,
          [scriptblock]$ReadFinishEvidence, [string]$ComparisonJob)

    $name = if ($ComparisonJob) { $ComparisonJob } else { "Native Windows packages / Execute Windows packages / Execute native Windows packages ($Target)" }
    $job = Get-P4kxWindowsSummaryJob $Jobs $name $Run $Attempt
    $outcome = 'Unavailable for this attempt'
    $conclusion = $null
    $lastStep = '—'
    $preFinishUpload = 'Upload original MSI phase diagnostics before Finish'
    if ($job) {
        $conclusion = Get-P4kxWindowsSummaryConclusion $job
        $outcome = "[$conclusion]($RunUrl/job/$($job.id))"
        $lastStep = Format-P4kxWindowsSummaryStep $job.steps @{
            'Installer metadata, upgrade, downgrade, rollback, CPU replacement and preservation' = 'Launch lifecycle'
            'Preserve original MSI phase checkpoint 1' = 'Preserve lifecycle checkpoint'
            'Observe the original ARM64 MSI Registry capture' = 'Observe Registry capture'
            'Observe the first original MSI install outcome' = 'Observe initial install'
            'Defer the outer MSI Finish wait for manual diagnosis' = 'Defer Finish'
            $preFinishUpload = 'Upload pre-Finish evidence'
            'Finish the original native MSI lifecycle' = 'Finish lifecycle'
            'Upload final original MSI lifecycle evidence' = 'Upload final evidence'
            'Record executed release payload evidence' = 'Record execution evidence'
        }
    }

    $suffix = "$Run-$Attempt-$Target"
    $activities = @(Find-P4kxWindowsSummaryArtifacts $Artifacts ([long]$Run) "^windows-msi-activity-$suffix-[0-9]{3}\.json\z" |
        Sort-Object -Property name -Descending | Select-Object -First 3)
    $observation = 'Unavailable'
    $activityTimestamp = $null
    $activeClient = $null
    $activityRequest = $null
    $observations = [Collections.Generic.List[hashtable]]::new()
    $links = @()
    foreach ($activity in $activities) {
        if (!$activityTimestamp) { $observation = 'Activity receipt unavailable or unverified' }
        $sequence = [int]($activity.name.Substring($activity.name.Length - 8, 3))
        $record = & $ReadActivity $activity
        $verified = ConvertTo-P4kxMsiSummaryActivity $record $Revision $Run $Attempt $Target $sequence
        if (!$verified) { continue }

        $observedAt = ConvertFrom-P4kxMsiSummaryUtc $record.observed_utc
        $sample = if ($record.activity_status -ceq 'observed') { Get-P4kxMsiSummaryActiveClient $record.activity }
        if (!$activityTimestamp) {
            $observation = $verified
            $activityTimestamp = $observedAt
            if ($record.request_status -ceq 'bound' -and $record.request_sha256 -is [string] -and
                $record.request_sha256 -cmatch '^[0-9a-f]{64}\z') {
                $activityRequest = $record.request_sha256
            }
            $links += "[Activity $sequence]($RunUrl/artifacts/$($activity.id))"
            $activeClient = $sample
            if ($null -eq $activeClient.cpu_ms) { break }
        } elseif ($observedAt -lt $activityTimestamp -and
            $sample.phase -ceq $activeClient.phase -and
            $sample.pid -eq $activeClient.pid -and $sample.started_utc_ms -eq $activeClient.started_utc_ms -and
            $null -ne $sample.cpu_ms -and $sample.cpu_ms -lt $activeClient.cpu_ms) {
            $observation += ", $($activeClient.label) CPU advanced by $($activeClient.cpu_ms - $sample.cpu_ms) ms"
            $links += "[Previous $($activeClient.label) sample]($RunUrl/artifacts/$($activity.id))"
            break
        }
    }

    if ($activityTimestamp) {
        $observations.Add(@{at=$activityTimestamp; text=$observation; request_sha256=$activityRequest})
    }
    $evidenceNames = [ordered]@{
        'Outer Finish stamp' = "windows-msi-finish-relay-$suffix-0[1-9]\.json"
        'Launch observation' = "windows-msi-finish-relay-$suffix-launch-observation\.json"
        'Pre-Finish evidence' = "windows-msi-observer-$suffix-pre-finish"
        'Final evidence' = "windows-msi-observer-$suffix-final"
    }
    $finalEvidence = $false
    $preFinishPublication = $null
    foreach ($entry in $evidenceNames.GetEnumerator()) {
        $artifact = Find-P4kxWindowsSummaryArtifacts $Artifacts ([long]$Run) ('^' + $entry.Value + '\z') |
            Sort-Object -Property name -Descending | Select-Object -First 1
        if ($artifact) {
            if ($entry.Key -ceq 'Final evidence') { $finalEvidence = $true }
            if ($entry.Key -ceq 'Pre-Finish evidence' -and $ReadPreFinishEvidence) {
                $preFinish = & $ReadPreFinishEvidence $artifact
                $verifiedPreFinish = @(Get-P4kxMsiSummaryPreFinishObservations $preFinish $Revision $Run $Attempt $Target)
                if ($verifiedPreFinish.Count -gt 0) {
                    $preFinishPublication = ConvertFrom-P4kxMsiSummaryUtc $artifact.created_at
                }
                foreach ($verified in $verifiedPreFinish) {
                    $observations.Add($verified)
                }
            }
            $links += "[$($entry.Key)]($RunUrl/artifacts/$($artifact.id))"
        }
    }
    if ($ReadFinishEvidence) {
        $requestDigests = @($observations.request_sha256 | Where-Object { $_ } | Select-Object -Unique)
        $wait = Get-P4kxMsiSummaryWaitObservation $Artifacts $Revision $Run $Attempt $Target $requestDigests $ReadFinishEvidence
        if ($wait) {
            $observations.Add($wait)
            $links += "[Latest verified Wait phase]($RunUrl/artifacts/$($wait.id))"
        }
    }
    $latestObservation = $null
    if ($observations.Count -gt 0) {
        $ordered = @($observations | Sort-Object -Property at -Stable)
        $latestObservation = $ordered[-1].at
        $verifiedTimeline = @($ordered.text)
        if (!$activityTimestamp) { $verifiedTimeline = @($observation) + $verifiedTimeline }
        $observation = $verifiedTimeline -join '; '
    }
    if ($ComparisonJob) { $observation += Format-P4kxComparisonTiming $job $latestObservation }
    if ($conclusion -cin @('cancelled', 'timed_out') -and !$finalEvidence) {
        $observation += '; No final evidence'
        $jobStart = ConvertFrom-P4kxMsiSummaryUtc $job.started_at
        $jobEnd = ConvertFrom-P4kxMsiSummaryUtc $job.completed_at
        $upload = $job.steps | Where-Object {
            $_.name -ceq $preFinishUpload -and $_.status -ceq 'in_progress' -and
                $null -eq $_.conclusion -and $null -eq $_.completed_at
        } | Select-Object -First 1
        $uploadStart = ConvertFrom-P4kxMsiSummaryUtc $upload.started_at
        if ($uploadStart -and $jobEnd -and $preFinishPublication -and
            $preFinishPublication -ge $uploadStart -and $preFinishPublication -le $jobEnd) {
            $published = $preFinishPublication.UtcDateTime.ToString("yyyy-MM-dd HH:mm:ss 'UTC'",
                [Globalization.CultureInfo]::InvariantCulture)
            $observation += "; Pre-Finish ZIP published; upload step has no recorded completion (published $published)"
        }
        if (!$ComparisonJob -and $jobStart -and $jobEnd -and $latestObservation -and $latestObservation -ge $jobStart -and $latestObservation -lt $jobEnd) {
            $gap = ($jobEnd - $latestObservation).TotalMinutes
            if ($gap -ge 1) {
                $minutes = [int][Math]::Round($gap)
                $observation += "; $minutes min without a newer verified observation before job ended"
            }
        }
    }
    if ($links.Count -eq 0) { $links = @('—') }
    return "| $Cpu | $outcome | $lastStep | $observation | $($links -join ', ') |"
}

function Write-P4kxWindowsMsiSummary {
    param([string]$ComparisonSourceRun, [string]$AdmissionDirectory)

    $repository = $env:GITHUB_REPOSITORY
    $run = $env:GITHUB_RUN_ID
    $attempt = $env:GITHUB_RUN_ATTEMPT
    $revision = $env:GITHUB_SHA
    if ($repository -cnotmatch '^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+\z' -or
        $run -cnotmatch '^[1-9][0-9]{0,17}\z' -or $attempt -cnotmatch '^[1-9][0-9]{0,8}\z' -or
        $revision -cnotmatch '^[0-9a-f]{40}\z') { throw 'Current GitHub Actions identity is invalid.' }

    $scope = if ($ComparisonSourceRun) {
        'Diagnostic only. Job conclusions and worker observations are separate. Gaps measure time from the latest verified sample to job end.'
    } else { 'The native job conclusions govern package acceptance.' }
    $summary = @(
        '## Native Windows MSI diagnostics', '',
        "Run $run, attempt $attempt. $scope", '',
        '| CPU | Native job | Last reported lifecycle step | Verified observations (runner UTC) | Published evidence |',
        '| --- | --- | --- | --- | --- |'
    )
    $readActivity = { param($Artifact) Read-P4kxMsiSummaryRecord $repository $Artifact 16KB }
    $readFinish = { param($Artifact) Read-P4kxMsiSummaryRecord $repository $Artifact 1KB }
    $readPreFinish = { param($Artifact) Read-P4kxMsiSummaryPreFinishEvidence $repository $Artifact }
    $base = "repos/$repository/actions/runs/$run"
    $jobs = @()
    $artifacts = @()
    try {
        $jobs = @(Get-P4kxMsiSummaryApiPages "$base/attempts/$attempt/jobs?per_page=100" |
            ForEach-Object { $_.jobs })
    } catch {
        Write-Warning 'Could not read exact native job metadata.'
    }
    try {
        $artifacts = @(Get-P4kxMsiSummaryApiPages "$base/artifacts?per_page=100" |
            ForEach-Object { $_.artifacts })
    } catch {
        Write-Warning 'Could not read published native artifact metadata.'
    }
    $runUrl = "https://github.com/$repository/actions/runs/$run"
    if ($ComparisonSourceRun) {
        . (Join-Path $PSScriptRoot 'windows-msi-comparison-activity.ps1')
        $readBytes = { param($Artifact) Read-P4kxMsiSummaryArtifactBytes $repository $Artifact 16KB }
        $prefix = 'Native Windows packages / Manual Windows MSI comparison / Compare original and synchronous callers'
        $summary | Add-Content -LiteralPath $env:GITHUB_STEP_SUMMARY -Encoding utf8NoBOM
        foreach ($target in 'x86_64-pc-windows-msvc', 'aarch64-pc-windows-msvc') {
            $cpu = if ($target -ceq 'x86_64-pc-windows-msvc') { 'AMD64' } else { 'ARM64' }
            $observed = "$prefix (observed) / Execute native Windows packages ($target)"
            $sync = "$prefix (synchronous) / Execute native Windows packages ($target)"
            Get-P4kxMsiSummaryRow "$cpu observed" $target $revision $run $attempt $runUrl $jobs $artifacts $readActivity $readPreFinish $readFinish $observed |
                Add-Content -LiteralPath $env:GITHUB_STEP_SUMMARY -Encoding utf8NoBOM
            $job = Get-P4kxWindowsSummaryJob $jobs $sync $run $attempt
            $identity = @{revision=$revision; run=$run; attempt=$attempt; target=$target}
            Get-P4kxSyncSummaryRow $cpu $job $identity $runUrl $ComparisonSourceRun $AdmissionDirectory $artifacts $readBytes |
                Add-Content -LiteralPath $env:GITHUB_STEP_SUMMARY -Encoding utf8NoBOM
        }
        return
    }
    $summary += Get-P4kxMsiSummaryRow AMD64 x86_64-pc-windows-msvc $revision $run $attempt $runUrl $jobs $artifacts $readActivity $readPreFinish $readFinish
    $summary += Get-P4kxMsiSummaryRow ARM64 aarch64-pc-windows-msvc $revision $run $attempt $runUrl $jobs $artifacts $readActivity $readPreFinish $readFinish
    $summary += @('', '## Native Windows build diagnostics', '',
        '| CPU | Native build job | Last reported build step | Published evidence |',
        '| --- | --- | --- | --- |')
    $summary += Get-P4kxWindowsBuildSummaryRow AMD64 x86_64-pc-windows-msvc $run $attempt $runUrl $jobs $artifacts
    $summary += Get-P4kxWindowsBuildSummaryRow ARM64 aarch64-pc-windows-msvc $run $attempt $runUrl $jobs $artifacts
    $summary | Add-Content -LiteralPath $env:GITHUB_STEP_SUMMARY -Encoding utf8NoBOM
}
