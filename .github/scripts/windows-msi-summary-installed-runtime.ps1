function Test-P4kxMsiSummaryInstalledRuntimeEvent {
    param($Event, [string]$Target, [string]$Architecture, [long]$JournalEvents, [long]$ObservedMilliseconds)

    $keys = @('schema', 'target', 'process_arch', 'sequence', 'id', 'parent', 'phase', 'status', 'utc_ms', 'elapsed_ms')
    return $Event -is [Collections.IDictionary] -and $Event.Count -eq $keys.Count -and
        @($Event.Keys | Where-Object { $_ -cnotin $keys }).Count -eq 0 -and
        (Test-P4kxMsiSummaryNumber $Event.schema 1 1) -and $Event.target -is [string] -and
        $Event.target -ceq $Target -and $Event.process_arch -is [string] -and $Event.process_arch -ieq $Architecture -and
        (Test-P4kxMsiSummaryNumber $Event.sequence $JournalEvents 1) -and
        (Test-P4kxMsiSummaryNumber $Event.id 2048 1) -and (Test-P4kxMsiSummaryNumber $Event.parent ($Event.id - 1) 1) -and
        (Test-P4kxMsiSummaryNumber $Event.utc_ms $ObservedMilliseconds 1) -and
        (Test-P4kxMsiSummaryNumber $Event.elapsed_ms 9007199254740991L) -and
        $Event.phase -is [string] -and $Event.status -is [string] -and $Event.status -cin @('begin', 'end', 'error')
}

function ConvertTo-P4kxMsiSummaryInstalledRuntime {
    param($Record, $Checkpoint, $Verified)

    $keys = @('schema', 'role', 'sequence', 'revision', 'run', 'attempt', 'target', 'request_sha256',
        'checkpoint_sha256', 'observed_utc', 'journal_events', 'runtime', 'last_leaf',
        'completed_success', 'native_completion_unproven', 'mutation_authority')
    if ($Record -isnot [Collections.IDictionary] -or $Record.Count -ne $keys.Count -or
        @($Record.Keys | Where-Object { $_ -cnotin $keys }).Count -ne 0 -or
        !(Test-P4kxMsiSummaryNumber $Record.schema 1 1) -or !(Test-P4kxMsiSummaryNumber $Record.sequence 3 3) -or
        $Checkpoint.record.original_install_phase -cne 'reached' -or
        $Record.role -isnot [string] -or $Record.role -cne 'native-msi-installed-runtime-observation') { return }
    foreach ($key in @('revision', 'run', 'attempt', 'target', 'request_sha256')) {
        if ($Record[$key] -isnot [string] -or $Record[$key] -cne $Checkpoint.record[$key]) { return }
    }
    if ($Record.checkpoint_sha256 -isnot [string] -or $Record.checkpoint_sha256 -cnotmatch '^[0-9a-f]{64}\z' -or
        $Record.checkpoint_sha256 -cne $Checkpoint.sha256 -or $Record.completed_success -isnot [bool] -or
        $Record.completed_success -or $Record.native_completion_unproven -isnot [bool] -or
        !$Record.native_completion_unproven -or $Record.mutation_authority -isnot [bool] -or
        $Record.mutation_authority -or
        !(Test-P4kxMsiSummaryNumber $Record.journal_events 2048 $Checkpoint.record.journal.events)) { return }

    $observed = ConvertFrom-P4kxMsiSummaryUtc $Record.observed_utc
    $checkpointAt = ConvertFrom-P4kxMsiSummaryUtc $Checkpoint.record.observed_utc
    if ($null -eq $observed -or $observed -lt $checkpointAt) { return }
    $architecture = switch -CaseSensitive ($Record.target) {
        'x86_64-pc-windows-msvc' { 'X64' }
        'aarch64-pc-windows-msvc' { 'Arm64' }
        default { return }
    }
    $runtime = $Record.runtime
    $leaf = $Record.last_leaf
    $upperTime = $observed.ToUnixTimeMilliseconds()
    if (!(Test-P4kxMsiSummaryInstalledRuntimeEvent $runtime $Record.target $architecture $Record.journal_events $upperTime) -or
        $runtime.phase -cne 'runtime/installed') { return }

    $eventTime = $runtime.utc_ms
    $detail = Format-P4kxMsiSummaryJournalEvent $runtime
    if ($null -ne $leaf) {
        if (!(Test-P4kxMsiSummaryInstalledRuntimeEvent $leaf $Record.target $architecture $Record.journal_events $upperTime) -or
            $leaf.phase -cnotmatch '^runtime/installed/(inventory(/(setup|runtime-dlls|distribution|binaries))?|cli|mcp|gui|receipt|profile)\z' -or
            ($leaf.phase -clike 'runtime/installed/inventory/*' -and $leaf.parent -le $runtime.id) -or
            ($leaf.phase -cnotlike 'runtime/installed/inventory/*' -and $leaf.parent -ne $runtime.id)) { return }
        if ($runtime.status -ceq 'begin') {
            if ($leaf.sequence -le $runtime.sequence -or $leaf.utc_ms -lt $runtime.utc_ms) { return }
            $eventTime = $leaf.utc_ms
        } elseif ($leaf.sequence -ge $runtime.sequence -or $leaf.utc_ms -gt $runtime.utc_ms -or $leaf.status -ceq 'begin') {
            return
        }
        $detail += ', ' + (Format-P4kxMsiSummaryJournalEvent $leaf)
    }
    $time = [DateTimeOffset]::FromUnixTimeMilliseconds($eventTime)
    if ($time -lt $Verified.at) { return }
    $date = $time.UtcDateTime.ToString("yyyy-MM-dd HH:mm:ss.fff 'UTC'", [Globalization.CultureInfo]::InvariantCulture)
    return @{at=$time; text="Installed runtime $date, $detail"; request_sha256=$Record.request_sha256}
}
