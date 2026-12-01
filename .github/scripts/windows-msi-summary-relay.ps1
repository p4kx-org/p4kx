function Read-P4kxMsiSummaryZipJson {
    param([IO.Compression.ZipArchive]$Archive, [string]$Name, [int]$MaximumBytes)

    $entries = @($Archive.Entries | Where-Object { $_.FullName -ceq $Name })
    if ($entries.Count -ne 1 -or $entries[0].Length -lt 1 -or $entries[0].Length -gt $MaximumBytes) { return }
    $bytes = [byte[]]::new([int]$entries[0].Length)
    $stream = $null
    try {
        $stream = $entries[0].Open()
        $stream.ReadExactly($bytes, 0, $bytes.Length)
        if ($stream.ReadByte() -ne -1) { return }
        $utf8 = [Text.UTF8Encoding]::new($false, $true)
        return ($utf8.GetString($bytes) | ConvertFrom-Json -AsHashtable -DateKind String -ErrorAction Stop)
    } catch {
        return
    } finally {
        if ($stream) { $stream.Dispose() }
    }
}

function ConvertFrom-P4kxMsiSummaryPreFinishArchive {
    param([byte[]]$Wire)

    if ($Wire.Length -lt 1 -or $Wire.Length -gt 64KB) { return }
    $memory = [IO.MemoryStream]::new($Wire, $false)
    $archive = $null
    try {
        $archive = [IO.Compression.ZipArchive]::new($memory, [IO.Compression.ZipArchiveMode]::Read)
        $relay = Read-P4kxMsiSummaryZipJson $archive 'relay-status.json' 2048
        $checkpoints = @(foreach ($sequence in 3, 2, 1) {
            $name = 'checkpoints/{0:d2}/checkpoint.json' -f $sequence
            $record = Read-P4kxMsiSummaryZipJson $archive $name 16KB
            if ($record) { @{ sequence = $sequence; record = $record } }
        })
        if ($relay -or $checkpoints.Count -gt 0) { return @{relay = $relay; checkpoints = $checkpoints} }
    } catch {
        return
    } finally {
        if ($archive) { $archive.Dispose() }
        $memory.Dispose()
    }
}

function Read-P4kxMsiSummaryPreFinishEvidence {
    param([string]$Repository, $Artifact)

    $bytes = Read-P4kxMsiSummaryArtifactBytes $Repository $Artifact 64KB
    if ($null -ne $bytes) { ConvertFrom-P4kxMsiSummaryPreFinishArchive $bytes }
}

function ConvertTo-P4kxMsiSummaryCheckpoint {
    param($Record, [string]$Revision, [string]$Run, [string]$Attempt, [string]$Target, [int]$Sequence)

    if ($Record -isnot [Collections.IDictionary] -or !(Test-P4kxMsiSummaryNumber $Record.schema 1 1) -or
        !(Test-P4kxMsiSummaryNumber $Record.sequence $Sequence $Sequence)) { return }
    foreach ($key in @('role', 'mode', 'revision', 'run', 'attempt', 'target', 'request_sha256')) {
        if ($Record[$key] -isnot [string]) { return }
    }
    if ($Record.role -cne 'native-msi-observer-checkpoint' -or $Record.mode -cne 'Lifecycle' -or
        $Record.revision -cne $Revision -or $Record.run -cne $Run -or
        $Record.attempt -cne $Attempt -or $Record.target -cne $Target -or
        $Record.request_sha256 -cnotmatch '^[0-9a-f]{64}\z' -or
        $Record.completed_success -isnot [bool] -or $Record.completed_success -or
        $Record.native_completion_unproven -isnot [bool] -or !$Record.native_completion_unproven -or
        $Record.mutation_authority -isnot [bool] -or $Record.mutation_authority) { return }

    $observed = ConvertFrom-P4kxMsiSummaryUtc $Record.observed_utc
    $journal = $Record.journal
    if ($null -eq $observed -or $journal -isnot [Collections.IDictionary] -or
        $journal.present -isnot [bool] -or !$journal.present -or $journal.complete -isnot [bool] -or
        !(Test-P4kxMsiSummaryNumber $journal.events 2048 1)) { return }
    $event = $journal.last_event
    if ($event -isnot [Collections.IDictionary] -or
        !(Test-P4kxMsiSummaryNumber $event.sequence $journal.events $journal.events) -or
        !(Test-P4kxMsiSummaryNumber $event.utc_ms ($observed.ToUnixTimeMilliseconds()) 1)) { return }
    $phase = Format-P4kxMsiSummaryJournalEvent $event
    if (!$phase) { return }
    $time = [DateTimeOffset]::FromUnixTimeMilliseconds($event.utc_ms).UtcDateTime.ToString(
        "yyyy-MM-dd HH:mm:ss.fff 'UTC'", [Globalization.CultureInfo]::InvariantCulture)
    return ('Pre-Finish checkpoint {0:d2}, {1}, {2}' -f $Sequence, $time, $phase)
}

function Format-P4kxMsiSummaryPreFinishEvidence {
    param($Evidence, [string]$Revision, [string]$Run, [string]$Attempt, [string]$Target)

    $relay = ConvertTo-P4kxMsiSummaryRelayStatus $Evidence.relay $Revision $Run $Attempt $Target
    if ($relay) { $relay }
    foreach ($checkpoint in $Evidence.checkpoints) {
        $event = ConvertTo-P4kxMsiSummaryCheckpoint $checkpoint.record $Revision $Run $Attempt $Target $checkpoint.sequence
        if ($event) { $event; break }
    }
}

function ConvertTo-P4kxMsiSummaryRelayStatus {
    param($Record, [string]$Revision, [string]$Run, [string]$Attempt, [string]$Target)

    $keys = @('schema', 'role', 'revision', 'run', 'attempt', 'target', 'phase', 'publish_attempt',
        'last_result', 'failed_uploads', 'request_status', 'observed_utc', 'diagnostic_only',
        'native_completion_unproven', 'mutation_authority')
    if ($Record -isnot [Collections.IDictionary] -or $Record.Count -ne $keys.Count -or
        @($Record.Keys | Where-Object { $_ -cnotin $keys }).Count -ne 0) { return }
    foreach ($key in @('role', 'revision', 'run', 'attempt', 'target', 'phase', 'last_result', 'request_status')) {
        if ($Record[$key] -isnot [string]) { return }
    }
    if (!(Test-P4kxMsiSummaryNumber $Record.schema 1 1) -or $Record.role -cne 'native-msi-relay-status' -or
        $Record.revision -cne $Revision -or $Record.run -cne $Run -or
        $Record.attempt -cne $Attempt -or $Record.target -cne $Target -or
        $Record.phase -cnotin @('launcher-entered', 'launcher-failed', 'relay-entered', 'relay-failed', 'publish-entered', 'publish-returned') -or
        $Record.last_result -cnotin @('not-attempted', 'uploaded', 'failed', 'timed-out', 'oversized') -or
        $Record.request_status -cnotin @('pending', 'bound', 'unreadable') -or
        !(Test-P4kxMsiSummaryNumber $Record.publish_attempt 224) -or
        !(Test-P4kxMsiSummaryNumber $Record.failed_uploads $Record.publish_attempt) -or
        $Record.diagnostic_only -isnot [bool] -or !$Record.diagnostic_only -or
        $Record.native_completion_unproven -isnot [bool] -or !$Record.native_completion_unproven -or
        $Record.mutation_authority -isnot [bool] -or $Record.mutation_authority) { return }

    $observed = ConvertFrom-P4kxMsiSummaryUtc $Record.observed_utc
    if ($null -eq $observed) { return }
    $time = $observed.UtcDateTime.ToString("yyyy-MM-dd HH:mm:ss 'UTC'", [Globalization.CultureInfo]::InvariantCulture)
    return "Pre-Finish relay $time, $($Record.phase), request $($Record.request_status), last upload $($Record.last_result), $($Record.failed_uploads)/$($Record.publish_attempt) failed"
}
