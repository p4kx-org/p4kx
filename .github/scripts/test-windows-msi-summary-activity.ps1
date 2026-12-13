. (Join-Path $PSScriptRoot 'windows-msi-summary.ps1')
$ErrorActionPreference = 'Stop'

$target = 'x86_64-pc-windows-msvc'
$revision = 'a' * 40
$runUrl = 'https://github.com/p4kx-org/p4kx/actions/runs/123'
$artifacts = @(1..4 | ForEach-Object {
    @{id=[long]$_; name=('windows-msi-activity-123-2-{0}-{1:d3}.json' -f $target, $_)
      expired=$false; workflow_run=@{id=123L}}
})
$job = @{
    name="Native Windows packages / Execute Windows packages / Execute native Windows packages ($target)"
    run_id=123L; run_attempt=2; id=100L; status='completed'; conclusion='cancelled'
    started_at='2026-12-01T04:00:00Z'; completed_at='2026-12-01T04:10:00Z'
}
$eventTime = [DateTimeOffset]::Parse('2026-12-01T04:02:00.123Z').ToUnixTimeMilliseconds()
$boundary = @{sequence=17; utc_ms=$eventTime; phase='runtime/installed/profile'; status='end'}
$source = @{
    schema=1; role='native-msi-lifecycle-diagnostic'; revision=$revision; run='123'; attempt='2'; target=$target
    diagnostic_only=$true; native_completion_unproven=$true; mutation_authority=$false
    request_status='bound'; request_sha256=('b' * 64); reason='heartbeat'
    activity_status='observed'; activity=@{journal=@{status='observed'; events=17; last_event=$boundary}}
}
$latestReceipt = $source + @{sequence=4; observed_utc='2026-12-01T04:03:00.123Z'}
$olderReceipt = $source + @{sequence=2; observed_utc='2026-12-01T04:02:01Z'}
$reads = [Collections.Generic.List[long]]::new()
function Get-ActivityRow {
    $reads.Clear()
    Get-P4kxMsiSummaryRow AMD64 $target $revision '123' '2' $runUrl @($job) $artifacts {
        param($Artifact)
        $reads.Add($Artifact.id)
        switch ($Artifact.id) {
            4 { $latestReceipt }
            3 { $foreign }
            2 { $olderReceipt }
            default { throw 'Read more than three activity receipts.' }
        }
    }
}

$expected = 'worker event 17 runtime/installed/profile/end at 2026-12-01 04:02:00.123 UTC (60 s before latest relay)'
$row = Get-ActivityRow
if (!$row.Contains($expected) -or !$row.Contains('Relay 2026-12-01 04:03:00 UTC, heartbeat') -or
    !$row.Contains('7 min without a newer verified observation') -or ($reads -join ',') -ne '4') {
    throw 'A heartbeat must preserve the independent event time and bound the telemetry gap.'
}

$latestReceipt.activity_status = 'timed-out'
$latestReceipt.activity = @{journal=@{status='observed'; events=17; last_event=($boundary.Clone())}}
$latestReceipt.activity.journal.last_event.phase = 'final-cleanup'
$foreign = $olderReceipt.Clone()
$foreign.sequence = 3
$foreign.request_sha256 = 'e' * 64
$row = Get-ActivityRow
if (($reads -join ',') -ne '4,3,2' -or !$row.Contains('activity evidence timed-out') -or
    !$row.Contains($expected) -or !$row.Contains("[Earlier worker event]($runUrl/artifacts/2)") -or
    !$row.Contains('7 min without a newer verified observation') -or $row -match 'final-cleanup|/artifacts/3\)') {
    throw 'A timed-out read must retain only an earlier matching event with its own link.'
}

$latestReceipt.activity_status = 'observed'
$latestReceipt.activity.journal.status = 'missing'
if (!(Get-ActivityRow).Contains($expected)) { throw 'A missing journal displaced an earlier verified event.' }
$olderReceipt.observed_utc = '2026-12-01T04:03:01Z'
if ((Get-ActivityRow).Contains('worker event')) { throw 'A later sample was treated as an earlier snapshot.' }
$olderReceipt.observed_utc = '2026-12-01T04:02:01Z'

foreach ($invalid in @(
    @{sequence=18}, @{sequence='17'}, @{utc_ms=-1}, @{utc_ms=$eventTime + 1000}, @{utc_ms=1.5},
    @{utc_ms=$true}, @{phase='unsafe | label'}, @{status="end`nraw"}
)) {
    $bad = $boundary.Clone()
    foreach ($key in $invalid.Keys) { $bad[$key] = $invalid[$key] }
    $olderReceipt.activity.journal.last_event = $bad
    if ((Get-ActivityRow) -match 'worker event|/artifacts/[23]\)|unsafe') {
        throw 'An invalid journal event supplied a phase, timestamp or source link.'
    }
}
$olderReceipt.activity.journal.last_event = $boundary
$latestReceipt.request_status = 'pending'
if ((Get-ActivityRow).Contains('worker event')) { throw 'An unbound relay inherited an unrelated journal event.' }

'PASS: separate relay and worker times, same-request fallback, bounded reads and rejected invalid events.'
