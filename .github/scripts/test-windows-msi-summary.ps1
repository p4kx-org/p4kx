. (Join-Path $PSScriptRoot 'windows-msi-summary.ps1')
$ErrorActionPreference = 'Stop'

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
    activity_status = 'observed'
    activity = @{
        journal = @{status = 'observed'; last_event = @{phase = 'msiexec/wait'; status = 'begin'}}
        engine = @{operation = 'rollback'; events = @(@{text = 'RAW-LOG-CONTENT'})}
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

function New-Artifact([long]$Id, [string]$Name, [long]$ArchiveRun = 123) {
    return @{id = $Id; name = $Name; expired = $false; workflow_run = @{id = $ArchiveRun}}
}

$artifacts = @(
    (New-Artifact 201 "windows-msi-activity-123-2-$target-005.json"),
    (New-Artifact 202 "windows-msi-activity-123-2-$target-008.json"),
    (New-Artifact 203 "windows-msi-activity-123-1-$target-100.json"),
    (New-Artifact 204 "windows-msi-activity-123-2-$target-999.json" 999),
    (New-Artifact 205 "windows-msi-finish-relay-123-2-$target-06.json"),
    (New-Artifact 206 "windows-msi-observer-123-2-$target-pre-finish"),
    (New-Artifact 207 "windows-msi-observer-123-1-$target-final")
)

$row = Get-P4kxMsiSummaryRow AMD64 $target $revision $run $attempt $url $jobs $artifacts {
    param($Artifact)
    if ($Artifact.id -ne 202) { throw 'The newest exact-attempt artifact was not selected.' }
    $receipt
}
if ($row -cnotmatch '\[cancelled\].*/job/100\)' -or $row -cnotmatch 'Finish lifecycle \(in_progress\)' -or
    $row -cnotmatch '2026-12-01 04:05:06 UTC, heartbeat, relay active, finishLaunchReceipt/end, msiexec/wait/begin, MSI rollback' -or
    $row -cnotmatch '/artifacts/202\)' -or $row -cnotmatch '/artifacts/205\)' -or $row -cnotmatch '/artifacts/206\)' -or
    $row -cmatch 'RAW-LOG-CONTENT|UNSTRUCTURED-STEP-NAME|/artifacts/(201|203|204|207)\)') {
    throw 'The native MSI summary did not preserve the exact attempt and permitted activity.'
}

$otherCpu = Get-P4kxMsiSummaryRow ARM64 aarch64-pc-windows-msvc $revision $run $attempt $url $jobs $artifacts {
    throw 'The other CPU evidence must not be accessed.'
}
if ($otherCpu -cne '| ARM64 | Unavailable for this attempt | — | Unavailable | — |') {
    throw 'A prior attempt or different CPU supplied missing exact-attempt evidence.'
}

$receipt.reason = 'UNSTRUCTURED-PUBLISH-REASON'
$receipt.finish_launch_activity.last.stage = 'UNSTRUCTURED-LAUNCH-PHASE'
$receipt.activity.journal.last_event.phase = @('msiexec/wait', 'UNSTRUCTURED-JOURNAL-PHASE')
$receipt.activity.engine.operation = 'UNSTRUCTURED-MSI-OPERATION'
$display = ConvertTo-P4kxMsiSummaryActivity $receipt $revision $run $attempt $target 8
if ($display -cne '2026-12-01 04:05:06 UTC, relay active') { throw 'Unapproved MSI activity fields reached the summary.' }

$misbound = ConvertTo-P4kxMsiSummaryActivity $receipt $revision $run 1 $target 8
if ($misbound) { throw 'The summary accepted a receipt from the wrong attempt.' }
$misbound = ConvertTo-P4kxMsiSummaryActivity $receipt $revision $run $attempt $target 9
if ($misbound) { throw 'The summary accepted a receipt from the wrong immutable artifact sequence.' }
$receipt.native_completion_unproven = $false
$assertsCompletion = ConvertTo-P4kxMsiSummaryActivity $receipt $revision $run $attempt $target 8
if ($assertsCompletion) { throw 'The diagnostic summary accepted a claim of native completion.' }
