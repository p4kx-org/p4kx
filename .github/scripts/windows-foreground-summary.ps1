# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

. (Join-Path $PSScriptRoot 'msi-diagnostic-budget.ps1')

<#
.SYNOPSIS
Binds the engine log to the active installer or raw PATH fixture.
#>
function Get-P4kxForegroundOperation {
    param($Journal, [string]$Scenario)

    $active = $Journal.active
    if ($active.Count -lt 2 -or $active[0] -cne 'worker') { return }
    foreach ($phase in $active) {
        if ($phase -isnot [string] -or $phase -cnotmatch '^[a-z0-9/-]+\z' -or
            !(Format-P4kxMsiSummaryJournalEvent @{phase=$phase;status='begin'})) { return }
    }
    if ($Scenario -ceq 'Product' -and $active[1].StartsWith('lifecycle/', [StringComparison]::Ordinal)) {
        $operation = $active[1].Split('/')[1]
        $depth = 2
    } elseif ($Scenario -ceq 'Path' -and $active.Count -ge 4 -and $active[1] -ceq 'raw-path-cases' -and
        $active[2] -cmatch '^raw/[a-z-]+\z' -and $active[3] -cmatch '^path-client/(install|uninstall)\z') {
        $operation = $active[2].Split('/')[1].Replace('-', '_') + '-' + $active[3].Split('/')[1]
        $depth = 4
    } else { return }

    $last = $Journal.recent[-1]
    if ($last.status -ceq 'begin') {
        if ($last.phase -cne $active[-1]) { return }
    } else {
        $active = $active + $last.phase
    }
    $nested = ($active | Select-Object -Skip $depth) -join ' '
    if ($nested -cnotmatch '^(msiexec/(pre-capture|start|wait( msiexec/terminate)?|post-capture))?\z') { return }
    return $operation
}

<#
.SYNOPSIS
Shows the observed log size and recognized engine events in sample order.
#>
function Format-P4kxForegroundEngine {
    param($Journal, [string]$Scenario)

    $engine = $Journal.engine
    if ($engine -isnot [Collections.IDictionary] -or $engine.status -isnot [string] -or
        !$engine.status.Equals('observed') -or $engine.operation -isnot [string] -or
        !(Test-P4kxMsiSummaryNumber $engine.log_bytes 9007199254740991) -or
        $engine.recent -isnot [array] -or $engine.recent.Count -gt 3 -or
        (!$engine.log_bytes -and $engine.recent.Count)) { return }
    $operation = Get-P4kxForegroundOperation $Journal $Scenario
    if (!$operation -or !$engine.operation.Equals($operation)) { return }
    $text = ", MSI log $operation ($($engine.log_bytes) bytes)"
    $events = @(Format-P4kxMsiSummaryEvents $engine.recent -InOrder)
    if ($events.Count) { $text += ", recent " + ($events -join ' → ') }
    return $text
}

function Test-P4kxUpgradeExitEvents($Snapshot, [long]$Sequence) {
    if ($Snapshot.active -isnot [array] -or $Snapshot.active.Count -ne 2 -or
        !'worker'.Equals($Snapshot.active[0]) -or !'lifecycle/upgrade'.Equals($Snapshot.active[1]) -or
        $Snapshot.recent -isnot [array] -or $Snapshot.recent.Count -ne 4) { return $false }
    for ($i = 0; $i -lt 4; $i++) {
        $event = $Snapshot.recent[$i]
        $phase = if ($i -lt 2) { 'msiexec/start' } else { 'msiexec/wait' }
        $status = if ($i % 2) { 'end' } else { 'begin' }
        if ($event -isnot [Collections.IDictionary] -or
            !(Test-P4kxMsiSummaryNumber $event.sequence $Sequence 1) -or
            $event.sequence -ne ($Sequence - 3 + $i) -or
            !(Test-P4kxMsiSummaryNumber $event.elapsed_ms 9007199254740991) -or
            !$phase.Equals($event.phase) -or !$status.Equals($event.status)) { return $false }
    }
    return $true
}

function Test-P4kxUpgradeExitBoundary($Item, $Journal) {
    if (!(Test-P4kxMsiSummaryNumber $Item.client_exit_code 0) -or
        !(Test-P4kxUpgradeExitEvents $Item $Item.sequence)) { return $false }
    if ($Item.sequence -lt $Journal.events) { return $true }
    if (!(Test-P4kxUpgradeExitEvents $Journal $Item.sequence)) { return $false }
    for ($i = 0; $i -lt $Item.recent.Count; $i++) {
        if ($Item.recent[$i].elapsed_ms -ne $Journal.recent[$i].elapsed_ms) { return $false }
    }
    return $true
}

<#
.SYNOPSIS
Shows the latest validated Product observation and the worker's own upload decision.
#>
function Format-P4kxForegroundBoundary {
    param($Journal, [long]$Observed, [int]$Sequence, [string]$Target)
    $names = @(Get-P4kxMsiBoundaryNames $Target)
    if ($Journal -isnot [Collections.IDictionary] -or $Journal.status -cne 'observed' -or
        !(Test-P4kxMsiSummaryNumber $Journal.events 2048 1) -or
        $Journal.boundaries -isnot [array] -or $Journal.boundaries.Count -lt 1 -or
        $Journal.boundaries.Count -gt ($names.Count + 1)) { return }
    $item = $Journal.boundaries[-1]
    if ($item -isnot [Collections.IDictionary] -or
        !(Test-P4kxMsiSummaryNumber $item.sequence $Journal.events 1) -or
        !(Test-P4kxMsiSummaryNumber $item.utc_ms $Observed 1) -or
        $item.active -isnot [array] -or $item.active.Count -notin 2,3 -or
        $item.active[0] -isnot [string] -or $item.active[0] -cne 'worker' -or
        $item.active[1] -isnot [string] -or
        $item.active[1] -cnotmatch '^lifecycle/([a-z0-9-]+)\z' -or $Matches[1] -cnotin $names) { return }
    $time = [DateTimeOffset]::FromUnixTimeMilliseconds($item.utc_ms).UtcDateTime.ToString('O')
    if ($item.active.Count -eq 2) {
        if (!(Test-P4kxUpgradeExitBoundary $item $Journal)) { return }
        $label = 'upgrade client exited 0'
    } else {
        if ($item.Contains('client_exit_code') -or $item.active[2] -isnot [string] -or
            $item.active[2] -cne 'msiexec/start') { return }
        $label = "pre-launch $($Matches[1])"
    }
    $text = ", $label event $($item.sequence) at $time"
    $worker = $item.worker
    if ($null -eq $worker) { return "$text, worker decision unknown" }
    if ($worker -isnot [Collections.IDictionary] -or $worker.status -isnot [string] -or
        !(Test-P4kxMsiSummaryNumber $worker.utc_ms $Observed $item.utc_ms)) { return }
    $decision = $worker.status
    if ($decision -ceq 'confirmed') {
        $maximum = if ($Sequence) { $Sequence - 1 } else { 64 }
        if (!(Test-P4kxMsiSummaryNumber $worker.sample $maximum 1)) { return }
        $decision += " sample $($worker.sample)"
    } elseif ($decision -cnotin 'expired','skipped-budget','unavailable' -or $null -ne $worker.sample) { return }
    $at = [DateTimeOffset]::FromUnixTimeMilliseconds($worker.utc_ms).UtcDateTime.ToString('O')
    return "$text, worker $decision at $at"
}

<#
.SYNOPSIS
Formats the last complete journal transition and its age when sampled.
#>
function Format-P4kxForegroundJournal {
    param($Journal, [string]$Scenario)
    if ($Journal -isnot [Collections.IDictionary] -or $Journal.status -isnot [string]) { return }
    if ($Journal.status -cne 'observed') {
        if ($Journal.status -cmatch '^(missing|unreadable|waiting|invalid|bounded|unbound|empty)\z') {
            return "journal $($Journal.status)"
        }
        return
    }
    if (!(Test-P4kxMsiSummaryNumber $Journal.events 2048 1) -or
        !(Test-P4kxMsiSummaryNumber $Journal.last_progress_age_ms) -or
        $Journal.recent -isnot [array] -or $Journal.recent.Count -notin 1..4 -or
        $Journal.active -isnot [array] -or $Journal.active.Count -gt 16) { return }
    $last = $Journal.recent[-1]
    if ($last -isnot [Collections.IDictionary] -or
        !(Test-P4kxMsiSummaryNumber $last.sequence $Journal.events $Journal.events)) { return }
    $event = Format-P4kxMsiSummaryJournalEvent $last
    if (!$event -or $event -cnotmatch '^[a-z0-9/-]+\z') { return }
    $scope = ''
    foreach ($phase in $Journal.active) {
        if ($phase -is [string] -and $phase -cmatch '^(lifecycle|raw)/[a-z0-9-]+\z' -and
            (Format-P4kxMsiSummaryJournalEvent @{phase=$phase;status='begin'}) -and $phase -cne $last.phase) {
            $scope = "$phase → "
            break
        }
    }
    $engine = Format-P4kxForegroundEngine $Journal $Scenario
    return "$($Journal.events) events, last $scope$event, age $($Journal.last_progress_age_ms) ms at sample$engine"
}

<#
.SYNOPSIS
Describes the shell result and the existence of the separate proof file.
#>
function Format-P4kxForegroundReturn {
    param($Record)
    $code = $Record.shell_exit_code
    $signal = $Record.shell_signal
    if (!$Record.Contains('shell_exit_code') -or !$Record.Contains('shell_signal') -or
        ($null -ne $code -and !(Test-P4kxMsiSummaryNumber $code 4294967295 -2147483648)) -or
        ($null -ne $signal -and ($signal -isnot [string] -or $signal -cnotmatch '^SIG[A-Z0-9]{1,16}\z')) -or
        $Record.proof_file -isnot [string] -or $Record.proof_file -cnotmatch '^(present|missing|unreadable)\z') { return }
    $result = "shell exit $($code ?? 'unknown')"
    if ($signal) { $result += ", signal $signal" }
    return "$result, proof file $($Record.proof_file) (presence check only)"
}

<#
.SYNOPSIS
Formats optional host and transfer measurements using only bounded numbers and fixed statuses.
#>
function Format-P4kxForegroundSampling {
    param($Sampling, [int]$Sequence)
    if ($Sampling -isnot [Collections.IDictionary] -or
        !(Test-P4kxMsiSummaryNumber $Sampling.elapsed_ms 1800000)) { return }
    $text = ", observer +$($Sampling.elapsed_ms) ms"
    if ($Sampling.Contains('available_mib')) {
        if (!(Test-P4kxMsiSummaryNumber $Sampling.available_mib)) { return }
        $text += ", available RAM $($Sampling.available_mib) MiB"
    }
    if (!$Sampling.Contains('previous')) { return $text }
    $p = $Sampling.previous
    if ($p -isnot [Collections.IDictionary] -or
        !(Test-P4kxMsiSummaryNumber $p.sequence 64 1) -or
        ($Sequence -and $p.sequence -ne ($Sequence - 1)) -or
        !(Test-P4kxMsiSummaryNumber $p.duration_ms $Sampling.elapsed_ms) -or
        !(Test-P4kxMsiSummaryNumber $p.unconfirmed $p.sequence) -or
        $p.status -isnot [string] -or $p.status -cnotmatch '^(acknowledged|failed|timeout)\z') { return }
    if ($p.status -ceq 'acknowledged') {
        if ($p.unconfirmed -eq $p.sequence) { return }
    } elseif (!$p.unconfirmed) { return }
    return "$text, transfer $($p.sequence) $($p.status) in $($p.duration_ms) ms, $($p.unconfirmed) unconfirmed through $($p.sequence)"
}

<#
.SYNOPSIS
Reads a single identity-bound observation for display without changing package acceptance.
#>
function Format-P4kxForegroundSample {
    param($Artifact, $Observation, [int]$Sequence = 0)
    $unavailable = ' (details unavailable)'
    # All rows share this allowance. Each in-flight download has its own eight-second limit.
    if ($Observation.clock.Elapsed.TotalSeconds -ge 32 -or $Observation.revision -cnotmatch '^[0-9a-f]{40}\z') {
        return $unavailable
    }
    $kind = if ($Sequence) { 'progress' } else { 'return' }
    $name = "windows-msi-$kind-$($Observation.suffix)"
    if ($Sequence) { $name += '-{0:d3}' -f $Sequence }
    if ($Artifact.name -isnot [string] -or !$Artifact.name.Equals($name)) { return $unavailable }
    $memory = $archive = $null
    try {
        $bytes = Read-P4kxMsiSummaryArtifactBytes $env:GITHUB_REPOSITORY $Artifact 16KB
        if ($null -eq $bytes) { return $unavailable }
        $memory = [IO.MemoryStream]::new($bytes, $false)
        $archive = [IO.Compression.ZipArchive]::new($memory, [IO.Compression.ZipArchiveMode]::Read)
        $record = Read-P4kxMsiSummaryZipJson $archive "$kind.json" 8KB -SingleObject
        if ($record -isnot [Collections.IDictionary] -or !(Test-P4kxMsiSummaryNumber $record.schema 1 1) -or
            $record.role -isnot [string] -or !$record.role.Equals("native-msi-foreground-$kind") -or
            $record.diagnostic_only -isnot [bool] -or !$record.diagnostic_only -or
            $record.native_completion_unproven -isnot [bool] -or !$record.native_completion_unproven -or
            $record.mutation_authority -isnot [bool] -or $record.mutation_authority) { return $unavailable }
        foreach ($field in 'revision','run','attempt','target','scenario') {
            if ($record[$field] -isnot [string] -or !$record[$field].Equals($Observation[$field])) { return $unavailable }
        }
        $at = ConvertFrom-P4kxMsiSummaryUtc $record.observed_utc
        if (!$at) { return $unavailable }
        $utc = $at.UtcDateTime.ToString("yyyy-MM-dd HH:mm:ss.fff 'UTC'", [Globalization.CultureInfo]::InvariantCulture)
        $detail = Format-P4kxForegroundJournal $record.journal $record.scenario
        if ($Sequence) {
            if (!(Test-P4kxMsiSummaryNumber $record.sequence $Sequence $Sequence) -or !$detail) { return $unavailable }
        } else {
            if ($record.Contains('sequence')) { return $unavailable }
            $result = Format-P4kxForegroundReturn $record
            if (!$result) { return $unavailable }
            $detail = "$result, $($detail ?? 'journal details unavailable')"
        }
        $sampling = Format-P4kxForegroundSampling $record.sampling $Sequence
        $boundary = if ($record.scenario -ceq 'Product') {
            Format-P4kxForegroundBoundary $record.journal $at.ToUnixTimeMilliseconds() $Sequence $record.target
        }
        return "<br>$utc · $detail$boundary$sampling"
    } catch {
        return $unavailable
    } finally {
        if ($archive) { $archive.Dispose() }
        if ($memory) { $memory.Dispose() }
    }
}
