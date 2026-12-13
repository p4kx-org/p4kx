# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

param([Parameter(Mandatory)][string]$Directory)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'windows-package-summary.ps1')
. (Join-Path $PSScriptRoot 'test-windows-foreground-summary.ps1')

function Assert-Summary([bool]$Condition, [string]$Message) {
    if (!$Condition) { throw $Message }
}

$target = 'x86_64-pc-windows-msvc'
$prefix = "Native Windows packages / Verify Windows ($target)"
$foreground = 'Run the native MSI lifecycle in the foreground'
$record = 'Verify both receipts and record the native release'
$jobs = @(
    @{name="Native Windows packages / Build native Windows ($target)"; id=10; run_id=42; run_attempt=1; status='completed'; conclusion='success'}
    @{name="$prefix / MSI Product ($target)"; id=11; run_id=42; run_attempt=1; status='completed'; conclusion='failure'
        runner_id=91; started_at='2026-01-01T11:00:00Z'; completed_at='2026-01-01T10:00:00Z'}
    @{name="$prefix / MSI Product ($target)"; id=12; run_id=42; run_attempt=2; status='completed'; conclusion='timed_out'
        runner_id=92; runner_name='private-host'; started_at='2026-01-02T12:00:00Z'; completed_at='2026-01-02T12:45:00Z'; steps=@(
        @{number=3; name=$foreground; status='in_progress'; started_at='2026-01-02T12:01:02.123+00:00'}
        @{number=4; name=$record; status='completed'; conclusion='skipped'}
        @{number=5; name='Post Checkout'; status='completed'; conclusion='success'}
    )}
    @{name="$prefix / MSI Path ($target)"; id=16; run_id=42; run_attempt=2; status='completed'; conclusion='success'}
    @{name="$prefix / Controls ($target)"; id=13; run_id=42; run_attempt=2; status='completed'; conclusion='failure'
        runner_id='private-runner'; started_at='private-start'; completed_at='2026-01-01T12:00:05Z'; steps=@(
        @{number=1; name='Controls'; status='completed'; conclusion='failure'; started_at='2026-01-01T12:00:00Z'; completed_at='2026-01-01T12:00:04Z'}
        @{number=2; name='Upload diagnostics'; status='completed'; conclusion='success'}
    )}
    @{name="$prefix / Portable ($target)"; id=14; run_id=43; run_attempt=2; status='completed'; conclusion='success'}
    @{name="$prefix / Portable ($target)"; id=15; run_id=42; run_attempt=3; status='completed'; conclusion='success'}
)
$files = @(
    @{name="windows-msi-ready-2-$target-Product"; id=21; workflow_run=@{id=42}; expired=$false}
    @{name="windows-msi-foreground-1-$target-Product"; id=22; workflow_run=@{id=42}; expired=$false}
    @{name="windows-msi-foreground-2-$target-Product"; id=23; workflow_run=@{id=42}; expired=$true}
    @{name="release-$target"; id=24; workflow_run=@{id=42}; expired=$false}
    @{name="windows-msi-ready-2-$target-Path"; id=26; workflow_run=@{id=42}; expired=$false}
    @{name="windows-msi-foreground-2-$target-Path"; id=27; workflow_run=@{id=42}; expired=$false}
    @{name="windows-msi-progress-2-$target-Product-010"; id=28; workflow_run=@{id=42}; expired=$false}
    @{name="windows-msi-progress-2-$target-Product-009"; id=29; workflow_run=@{id=42}; expired=$false}
    @{name="windows-msi-progress-2-$target-Product-011"; id=30; workflow_run=@{id=42}; expired=$true}
    @{name="windows-msi-progress-2-$target-Product-012"; id=31; workflow_run=@{id=43}; expired=$false}
    @{name="windows-msi-progress-2-$target-Product-013.json"; id=32; workflow_run=@{id=42}; expired=$false}
    @{name="windows-msi-progress-2-$target-Path-001"; id=33; workflow_run=@{id=42}; expired=$false}
    @{name="windows-msi-progress-2-$target-Path-002"; id=34; workflow_run=@{id=42}; expired=$false}
    @{name="windows-msi-progress-2-$target-Path-002"; id=35; workflow_run=@{id=42}; expired=$false}
    @{name="windows-msi-progress-1-$target-Product-031"; id=36; workflow_run=@{id=42}; expired=$false}
    @{name="windows-msi-return-2-$target-Product"; id=37; workflow_run=@{id=42}; expired=$false}
    @{name="windows-msi-return-1-$target-Product"; id=38; workflow_run=@{id=42}; expired=$false}
    @{name="windows-msi-return-2-$target-Path"; id=39; workflow_run=@{id=42}; expired=$true}
    @{name="windows-msi-return-2-$target-Path"; id=40; workflow_run=@{id=43}; expired=$false}
    @{name="windows-portable-2-$target"; id=25; workflow_run=@{id=43}; expired=$false}
)
$jobPage = @{jobs=$jobs} | ConvertTo-Json -Depth 6 | ConvertFrom-Json -AsHashtable -DateKind String
$filePage = @{artifacts=$files} | ConvertTo-Json -Depth 6 | ConvertFrom-Json -AsHashtable
function Get-P4kxMsiSummaryApiPages([string]$Path) {
    if ($Path -ceq 'repos/p4kx-org/p4kx/actions/runs/42/jobs?filter=all&per_page=100' -and !$script:noJobs) { return $script:jobPage }
    if ($Path -ceq 'repos/p4kx-org/p4kx/actions/runs/42/artifacts?per_page=100' -and !$script:noFiles) { return $script:filePage }
    throw 'Metadata unavailable'
}

$root = (New-Item -ItemType Directory -Path $Directory).FullName
$saved = @($env:GITHUB_REPOSITORY, $env:GITHUB_RUN_ID, $env:GITHUB_RUN_ATTEMPT, $env:GITHUB_STEP_SUMMARY, $env:GITHUB_SHA)
try {
    $env:GITHUB_REPOSITORY = 'p4kx-org/p4kx'
    $env:GITHUB_RUN_ID = '42'
    $env:GITHUB_RUN_ATTEMPT = '2'
    $env:GITHUB_SHA = 'a' * 40
    Initialize-ForegroundArchives $filePage.artifacts
    $env:GITHUB_STEP_SUMMARY = Join-Path $root 'report.md'
    Write-P4kxWindowsPackageSummary
    $report = Get-Content -Raw -LiteralPath $env:GITHUB_STEP_SUMMARY
    foreach ($text in '| Build | 2 (current) | No unique job reported', '| Build | 1 (previous) | [success]',
        '| MSI Product | 2 (current) | [timed_out]', '| MSI Product | 1 (previous) | [failure]', "[$foreground]",
        '/job/12#step:3:1) (reported running)', '/job/13#step:1:1) (failure, 4s)', 'Upload diagnostics',
        '/artifacts/21)', '/artifacts/22)', '/artifacts/24)', '### aarch64-pc-windows-msvc') {
        Assert-Summary ($report.Contains($text)) "Missing Windows summary detail $text."
    }
    $rows = $report -split '\r?\n'
    $pathRow = $rows | Where-Object { $_.StartsWith('| MSI Path | 2 (current)') -and $_.Contains('/job/16)') }
    $productRow = $rows | Where-Object { $_.StartsWith('| MSI Product | 2 (current)') -and $_.Contains('/job/12)') }
    $priorRow = $rows | Where-Object { $_.StartsWith('| MSI Product | 1 (previous)') -and $_.Contains('/job/11)') }
    Assert-Summary ($pathRow -match '\[success\].+/artifacts/26\).+/artifacts/27\).+Snapshot 001.+/artifacts/33\) \(newer sequence ambiguous\)') 'Path evidence must retain the last unique diagnostic.'
    Assert-Summary ($productRow -match '\[timed_out\].+/artifacts/21\).+Snapshot 010.+/artifacts/28\)') 'A Product timeout must retain only its own latest available snapshot.'
    Assert-Summary ($priorRow -match 'Snapshot 031.+/artifacts/36\)') 'Earlier attempts need their own snapshot.'
    Assert-Summary ($productRow.Contains('job 12 · runner 92 · 2026-01-02T12:00:00Z to 2026-01-02T12:45:00Z')) 'A timeout needs its own host assignment and job interval.'
    Assert-Summary ($productRow.Contains('(reported running) 2026-01-02T12:01:02.123Z to end unavailable')) 'The job end must never supply a missing step end.'
    Assert-Summary ($priorRow.Contains('job 11 · runner 91 · 2026-01-01T11:00:00Z to end unavailable')) 'Keep attempts separate and reject reversed bounds.'
    Assert-Summary ($report.Contains('job 13 · runner unavailable · start unavailable to 2026-01-01T12:00:05Z')) 'Preserve valid bounds independently.'
    Assert-Summary ($report -cnotmatch 'private-(host|runner|start)') 'Never print host names or unvalidated job metadata.'
    Assert-Summary (!$pathRow.Contains(' · runner ')) 'Successful jobs keep the compact summary.'
    Assert-Summary ((($script:requested | Sort-Object) -join ',') -ceq '28,36,37,38') 'Only the affected attempts and latest unique samples may be downloaded.'
    Assert-Summary ($productRow.Contains('2026-12-04 14:30:39.203 UTC · 401 events, last lifecycle/rollback → msiexec/wait/begin, age 2130 ms at sample') -and
        $productRow.Contains('shell exit 0, proof file present (presence check only), journal unreadable') -and
        $priorRow.Contains('shell exit unknown, signal SIGTERM, proof file missing')) 'Lost hosts need inline observations separate from the job outcome.'
    Assert-Summary ($productRow.Contains('[Shell return (diagnostic)](https://github.com/p4kx-org/p4kx/actions/runs/42/artifacts/37)') -and
        !$productRow.Contains('/artifacts/38)') -and $priorRow.Contains('/artifacts/38)') -and !$priorRow.Contains('/artifacts/37)')) 'Shell returns must stay with their own attempt even when the job timed out.'
    Assert-Summary (!$pathRow.Contains('Shell return') -and $report -notmatch '/artifacts/(39|40)\)') 'A foreign or expired shell return must stay unlinked.'
    Assert-Summary (!$report.Contains('Snapshot 009') -and $report -notmatch '/artifacts/(29|30|31|32|34|35)\)') 'Foreign, malformed, duplicate or older snapshots must stay unlinked.'
    foreach ($text in $record, 'Post Checkout', '/job/14)', '/job/15)', '/artifacts/23)', '/artifacts/25)') {
        Assert-Summary (!$report.Contains($text)) "Unrelated or skipped evidence appeared in the summary $text."
    }
    Test-ForegroundRejections
    $script:archives['28'] = [byte[]]@(1)
    $env:GITHUB_STEP_SUMMARY = Join-Path $root 'lost-sample.md'
    Write-P4kxWindowsPackageSummary 3>$null
    $report = Get-Content -Raw -LiteralPath $env:GITHUB_STEP_SUMMARY
    Assert-Summary ($report.Contains('/artifacts/28) (details unavailable)') -and $report.Contains('shell exit 0')) 'A failed download must retain links and independent details.'
    $script:noJobs = $true
    $env:GITHUB_STEP_SUMMARY = Join-Path $root 'no-jobs.md'
    Write-P4kxWindowsPackageSummary
    $report = Get-Content -Raw -LiteralPath $env:GITHUB_STEP_SUMMARY
    Assert-Summary ($report.Contains('Job metadata unavailable') -and $report.Contains('/artifacts/21)') -and
        !$report.Contains('[success]')) 'Surviving files cannot establish job completion.'
    $script:noJobs = $false
    $script:noFiles = $true
    $env:GITHUB_STEP_SUMMARY = Join-Path $root 'no-files.md'
    Write-P4kxWindowsPackageSummary
    $report = Get-Content -Raw -LiteralPath $env:GITHUB_STEP_SUMMARY
    Assert-Summary ($report.Contains('Artifact metadata unavailable') -and $report.Contains('[timed_out]')) 'Missing artifacts must retain job status.'
    Write-Output 'PASS Windows summaries preserve attempt scope, interrupted steps and partial evidence.'
} finally {
    $env:GITHUB_REPOSITORY = $saved[0]
    $env:GITHUB_RUN_ID = $saved[1]
    $env:GITHUB_RUN_ATTEMPT = $saved[2]
    $env:GITHUB_STEP_SUMMARY = $saved[3]
    $env:GITHUB_SHA = $saved[4]
}
