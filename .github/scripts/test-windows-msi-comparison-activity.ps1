param([Parameter(Mandatory)][string]$Directory)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'windows-msi-summary.ps1')

function Get-Digest([string]$Path) {
    return (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

function New-Sample([long]$Id, [string]$Name, $Record) {
    $script:payloads[$Id] = [Text.Encoding]::UTF8.GetBytes(($Record | ConvertTo-Json -Depth 12 -Compress))
    return @{id=$Id; name=$Name; workflow_run=@{id=123L}; expired=$false}
}

function Get-P4kxMsiSummaryApiPages([string]$Path) {
    if ($Path -ceq 'repos/p4kx-org/p4kx/actions/runs/123/attempts/2/jobs?per_page=100') { return @{jobs=$script:callers} }
    if ($Path -ceq 'repos/p4kx-org/p4kx/actions/runs/123/artifacts?per_page=100') { return @{artifacts=$script:samples} }
    throw 'Unexpected metadata request.'
}

function Read-P4kxMsiSummaryArtifactBytes([string]$Repository, $Artifact, [int]$MaximumBytes) {
    if ($Artifact.id -eq 999) { return }
    if ($Repository -cne 'p4kx-org/p4kx' -or $MaximumBytes -gt 16KB) { throw 'Unexpected receipt request.' }
    return ,$script:payloads[$Artifact.id]
}

function Invoke-Report([string]$Name, [string]$SourceRun='122') {
    $env:GITHUB_STEP_SUMMARY = Join-Path $Directory "$Name.md"
    Write-P4kxWindowsMsiSummary -ComparisonSourceRun $SourceRun -AdmissionDirectory $Directory
    return Get-Content -LiteralPath $env:GITHUB_STEP_SUMMARY -Raw
}

$environment = @{}
foreach ($key in 'GITHUB_REPOSITORY','GITHUB_RUN_ID','GITHUB_RUN_ATTEMPT','GITHUB_SHA','GITHUB_STEP_SUMMARY') {
    $environment[$key] = [Environment]::GetEnvironmentVariable($key)
}
try {
    $env:GITHUB_REPOSITORY='p4kx-org/p4kx'
    $env:GITHUB_RUN_ID='123'
    $env:GITHUB_RUN_ATTEMPT='2'
    $env:GITHUB_SHA='a'*40
    $target='aarch64-pc-windows-msvc'
    $scope=@{revision=$env:GITHUB_SHA; run='123'; attempt='2'; target=$target}
    $root=Join-Path $Directory "msi-comparison-admission-2-synchronous-$target"
    $bundle=(New-Item -ItemType Directory -Path (Join-Path $root "windows-inputs/retry/windows-build-$target") -Force).FullName
    $inventory=Join-Path $bundle 'msi-comparison-inputs.json'
    $admission=Join-Path $root 'comparison-inputs.json'
    $files=@{'package/example.msi'=('b'*64); 'comparison/p4kx-msi-registry-fixture.exe'=('c'*64)}
    @{target=$target; revision=$env:GITHUB_SHA; producer_run='122'; files=$files} |
        ConvertTo-Json | Set-Content -LiteralPath $inventory -Encoding utf8NoBOM
    $manifests=@{$target=Get-Digest $inventory}
    ($scope + @{leg='synchronous'; producer_run='122'; manifests=$manifests}) |
        ConvertTo-Json | Set-Content -LiteralPath $admission -Encoding utf8NoBOM
    $binding=@{
        admission_sha256=Get-Digest $admission
        inventory_sha256=Get-Digest $inventory
        worker_sha256=Get-Digest (Join-Path $PSScriptRoot 'check-msi.ps1')
        msi_sha256=$files['package/example.msi']
        registry_fixture_sha256=$files['comparison/p4kx-msi-registry-fixture.exe']
    }

    $script:callers=@(foreach ($leg in 'observed','synchronous') {
        $prefix='Native Windows packages / Manual Windows MSI comparison / Compare original and synchronous callers'
        @{id=$(if ($leg -eq 'observed') { 800L } else { 801L }); run_id=123L; run_attempt=2
          name="$prefix ($leg) / Execute native Windows packages ($target)"
          status='completed'; conclusion='cancelled'; started_at='2026-12-03T17:00:00Z'; completed_at='2026-12-03T17:55:00Z'
          steps=@(@{name='Execute the native MSI lifecycle synchronously'; number=25; status='in_progress'})}
    })
    $base=$scope + @{schema=1; native_completion_unproven=$true; mutation_authority=$false}
    $direct=$base + @{leg='synchronous'; binding=$binding}
    $marker=$direct + @{role='native-msi-sync-marker'; sequence=38; phase='upgrade'; status='end'
        utc_ms=[DateTimeOffset]::Parse('2026-12-03T17:03:00Z').ToUnixTimeMilliseconds()}
    $event=@{sequence=490; phase='final-cleanup'; status='begin'; utc_ms=$marker.utc_ms + 1500}
    $activity=$direct + @{role='native-msi-sync-activity'; sequence=1; observed_utc='2026-12-03T17:03:20.000Z'
        diagnostic_only=$true; activity=@{inputs='observed'; worker=@{status='observed'}
        result=@{status='observed'; reported_success=$false}; journal=@{status='observed'; events=490; last_event=$event}}}
    $observed=$base + @{role='native-msi-lifecycle-diagnostic'; sequence=1; observed_utc='2026-12-03T17:03:30.000Z'
        diagnostic_only=$true; reason='heartbeat'}
    $script:payloads=@{}
    $invalid=$activity.Clone()
    $invalid.sequence=2
    $invalid.attempt='1'
    $script:samples=@(
        New-Sample 901 "msi-sync-123-2-$target-38-upgrade-end.json" $marker
        New-Sample 902 "msi-sync-activity-123-2-$target-001.json" $activity
        New-Sample 903 "windows-msi-activity-123-2-$target-001.json" $observed
        New-Sample 904 "msi-sync-activity-123-2-$target-002.json" $invalid
        New-Sample 999 "msi-sync-activity-123-2-$target-003.json" $activity
    )
    $report=Invoke-Report 'matched'
    foreach ($required in 'AMD64 synchronous | Unavailable','ARM64 observed | [cancelled]','ARM64 synchronous | [cancelled]',
        'Synchronous lifecycle (in_progress)', 'Marker 38, upgrade/end','event 490 final-cleanup/begin',
        '2026-12-03 17:03:01.500 UTC (18.5 s before latest relay)',
        'worker reported failure','job 3300s, last verified observation at +200s, gap 3100s',
        'last verified observation at +210s, gap 3090s','/artifacts/901)','/artifacts/902)','/artifacts/903)') {
        if (!$report.Contains($required)) { throw "Missing comparison result $required." }
    }
    if ($report -match '/artifacts/(904|999)') { throw 'A stale or unverified receipt displaced the matching sample.' }
    $later = $activity.Clone()
    $later.sequence = 3
    $later.observed_utc = '2026-12-03T17:04:20.000Z'
    $later.activity = @{inputs='timed-out'}
    $script:samples = @($script:samples | Where-Object { $_.id -ne 999 })
    $script:samples += New-Sample 905 "msi-sync-activity-123-2-$target-003.json" $later
    $retained = Invoke-Report 'earlier-worker'
    foreach ($required in 'Activity 3, worker binding unavailable', 'event 490 final-cleanup/begin',
        '78.5 s before latest relay', 'last verified observation at +260s, gap 3040s',
        '/artifacts/905)', '/artifacts/902)') {
        if (!$retained.Contains($required)) { throw "Missing earlier synchronous evidence $required." }
    }
    if ($retained.Contains('worker reported failure')) { throw 'An earlier worker result replaced the current observation.' }
    $mismatch=Invoke-Report 'wrong-producer' '124'
    if ($mismatch -notmatch 'No verified marker, No verified activity, job 3300s, gap unavailable' -or
        $mismatch -match '/artifacts/90[12]' -or !$mismatch.Contains('/artifacts/903)')) {
        throw 'An invalid admission must leave the other caller visible and withhold both synchronous observations.'
    }
    $script:samples=@()
    $empty=Invoke-Report 'missing'
    if ($empty -match '/artifacts/|last verified observation at' -or !$empty.Contains('gap unavailable')) {
        throw 'Missing receipts must leave the gap unknown.'
    }
    'PASS: native comparison identity, separate outcomes, receipt fallback and observation gaps.'
} finally {
    foreach ($key in $environment.Keys) { [Environment]::SetEnvironmentVariable($key,$environment[$key]) }
}
