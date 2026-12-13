function Get-P4kxMsiJournalBoundary {
    param($Journal, [DateTimeOffset]$Observed)

    if ($Journal -isnot [Collections.IDictionary] -or !(Test-P4kxMsiSummaryNumber $Journal.events 2048 1)) { return }
    $event = $Journal.last_event
    if ($event -isnot [Collections.IDictionary] -or
        !(Test-P4kxMsiSummaryNumber $event.sequence $Journal.events $Journal.events) -or
        !(Test-P4kxMsiSummaryNumber $event.utc_ms ($Observed.ToUnixTimeMilliseconds()) 1)) { return }
    $phase = Format-P4kxMsiSummaryJournalEvent $event
    if (!$phase) { return }
    $time = [DateTimeOffset]::FromUnixTimeMilliseconds($event.utc_ms)
    $utc = $time.UtcDateTime.ToString("yyyy-MM-dd HH:mm:ss.fff 'UTC'", [Globalization.CultureInfo]::InvariantCulture)
    return @{at=$time; utc=$utc; phase=$phase; sequence=$event.sequence}
}

function Format-P4kxMsiWorkerBoundary {
    param($Journal, [DateTimeOffset]$Observed, [DateTimeOffset]$LatestRelay)

    if ($Observed -gt $LatestRelay) { return }
    $event = Get-P4kxMsiJournalBoundary $Journal $Observed
    if (!$event) { return }
    $age = ($LatestRelay - $event.at).TotalSeconds.ToString('0.###', [Globalization.CultureInfo]::InvariantCulture)
    return "worker event $($event.sequence) $($event.phase) at $($event.utc) ($age s before latest relay)"
}

function Get-P4kxMsiActivityEvidence {
    param($Activities, [scriptblock]$ReadActivity, [string]$Revision, [string]$Run, [string]$Attempt,
          [string]$Target, [string]$RunUrl)

    $latest = $null
    $worker = $null
    $client = $null
    foreach ($artifact in $Activities) {
        $sequence = [int]($artifact.name.Substring($artifact.name.Length - 8, 3))
        $record = & $ReadActivity $artifact
        $verified = ConvertTo-P4kxMsiSummaryActivity $record $Revision $Run $Attempt $Target $sequence
        if (!$verified) { continue }

        $at = ConvertFrom-P4kxMsiSummaryUtc $record.observed_utc
        $digest = if ($record.request_status -is [string] -and $record.request_status -ceq 'bound' -and
            $record.request_sha256 -is [string] -and $record.request_sha256 -cmatch '^[0-9a-f]{64}\z') {
            $record.request_sha256
        }
        $url = "$RunUrl/artifacts/$($artifact.id)"
        $observed = $record.activity_status -is [string] -and $record.activity_status -ceq 'observed'
        $sample = if ($observed) { Get-P4kxMsiSummaryActiveClient $record.activity }
        $first = !$latest
        if ($first) {
            $latest = @{at=$at; text="Relay $verified"; request_sha256=$digest; links=@("[Activity $sequence]($url)")}
            if (!$digest) { break }
            if ($null -ne $sample.cpu_ms) { $client = $sample }
        } elseif ($digest -cne $latest.request_sha256 -or $at -gt $latest.at) {
            continue
        }

        $journal = $record.activity.journal
        if (!$worker -and $observed -and $journal.status -is [string] -and $journal.status -ceq 'observed') {
            $worker = Format-P4kxMsiWorkerBoundary $journal $at $latest.at
            if ($worker) {
                $latest.text += ", $worker"
                if (!$first) { $latest.links += "[Earlier worker event]($url)" }
            }
        }
        if ($client -and $at -lt $latest.at -and $sample.phase -ceq $client.phase -and
            $sample.pid -eq $client.pid -and $sample.started_utc_ms -eq $client.started_utc_ms -and
            $null -ne $sample.cpu_ms -and $sample.cpu_ms -lt $client.cpu_ms) {
            $latest.text += ", $($client.label) CPU advanced by $($client.cpu_ms - $sample.cpu_ms) ms"
            $latest.links += "[Previous $($client.label) sample]($url)"
            $client = $null
        }
        if ($worker -and !$client) { break }
    }
    if ($latest -and !$worker) { $latest.text += ', journal boundary unavailable' }
    return $latest
}
