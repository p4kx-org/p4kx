function Get-P4kxMsiObservedProcess([int]$ProcessId, [long]$StartedTicks) {
    $process = Get-Process -Id $ProcessId -ErrorAction SilentlyContinue
    $state = 'absent'
    if ($null -ne $process) {
        try {
            $state = if ($process.StartTime.ToUniversalTime().Ticks -ne $StartedTicks) { 'pidReused' }
                elseif ($process.HasExited) { 'exited' } else { 'running' }
        } catch { $state = 'unavailable' }
        finally { $process.Dispose() }
    }
    return @{ pid=$ProcessId; started_utc_ticks=$StartedTicks; state=$state }
}

function Assert-P4kxMsiProgressReadiness($Context, $Ready, [string]$LaunchDigest) {
    if ($Ready.request_sha256 -cne $Context.digest -or $Ready.launch_sha256 -cne $LaunchDigest) {
        throw 'Finish readiness belongs to a foreign MSI launch.'
    }
}

function Read-P4kxMsiFinishJournalSample([string]$Path, [string]$Target, $Capture) {
    $sample = @{ capture=$Capture;events=$null;last_event=$null;terminal_journal_state=$null;failure_type=$null }
    if ($Capture.status -cne 'captured') { return $sample }
    try {
        $events = [Collections.Generic.List[hashtable]]::new()
        $journal = Read-P4kxMsiPhaseJournal $Path -ObservedEvents $events
        $arch = (Get-P4kxPlatform -Target $Target).runner_arch
        foreach ($event in $events) {
            if ($event.target -cne $Target -or $event.process_arch -ine $arch) {
                throw 'Finish sample contains a foreign native phase.'
            }
        }
        $sample.events = $journal.events
        $sample.last_event = $journal.last_event
        if ($journal.complete -and $journal.active.Count -eq 0 -and $journal.terminal -cin @('end','error') -and
            $journal.last_event.phase -ceq 'worker' -and $journal.last_event.status -ceq $journal.terminal) {
            $sample.terminal_journal_state = $journal.terminal
        }
    } catch { $sample.failure_type = $_.Exception.GetType().FullName }
    return $sample
}

function Get-P4kxMsiFinishJournalChange($Early, $Late, [string]$LatePath) {
    if ($null -eq $Early.events -or $null -eq $Late.events) { return 'unavailable' }
    if ($Late.events -lt $Early.events -or $Late.capture.bytes -lt $Early.capture.bytes) { return 'notAppendOnly' }
    try {
        $stream = [IO.File]::Open($LatePath, 'Open', 'Read', 'Read')
        try {
            $prefix = [byte[]]::new([int]$Early.capture.bytes)
            $stream.ReadExactly($prefix)
            $digest = [Convert]::ToHexStringLower([Security.Cryptography.SHA256]::HashData($prefix))
        } finally { $stream.Dispose() }
    } catch { return 'unavailable' }
    if ($digest -cne $Early.capture.sha256) { return 'notAppendOnly' }
    if ($Late.events -eq $Early.events) { return 'unchanged' }
    return 'advanced'
}
