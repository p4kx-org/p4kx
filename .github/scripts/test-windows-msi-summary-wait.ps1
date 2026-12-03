. (Join-Path $PSScriptRoot 'windows-msi-summary.ps1')
$ErrorActionPreference = 'Stop'

$revision = 'a' * 40
$run = '123'
$attempt = '2'
$target = 'x86_64-pc-windows-msvc'
$url = "https://github.com/p4kx-org/p4kx/actions/runs/$run"
$requestHash = 'b' * 64
$launchHash = 'c' * 64
$identity = @{schema=1; revision=$revision; run=$run; attempt=$attempt; target=$target}
$suffix = "$run-$attempt-$target"
$prefix = "windows-msi-finish-relay-$suffix"
$artifacts = @(foreach ($pair in @(
    @{id=1; name="windows-msi-activity-$suffix-001.json"},
    @{id=2; name="windows-msi-observer-$suffix-pre-finish"},
    @{id=3; name="$prefix-06.json"},
    @{id=4; name="$prefix-worker-finishWaitFirstProbe-end.json"},
    @{id=5; name="$prefix-worker-finishWaitReceipt-end.json"},
    @{id=6; name="$prefix-worker-finishWaitDigest-end.json"}
)) {
    @{id=[long]$pair.id; name=$pair.name; workflow_run=@{id=[long]$run}; expired=$false}
})
$fixtureActivity = $identity + @{
    role='native-msi-lifecycle-diagnostic'; sequence=1; reason='change'; request_status='bound'
    request_sha256=$requestHash; observed_utc='2026-12-01T04:05:00Z'; activity_status='observed'
    diagnostic_only=$true; native_completion_unproven=$true; mutation_authority=$false
    activity=@{journal=@{status='observed'; events=4; last_event=@{
        phase='preamble/current-metadata'; status='begin'; sequence=4
        utc_ms=[DateTimeOffset]::Parse('2026-12-01T04:04:59Z').ToUnixTimeMilliseconds()
    }}}
}
$checkpoint = $identity + @{
    role='native-msi-observer-checkpoint'; mode='Lifecycle'; sequence=3; request_sha256=$requestHash
    observed_utc='2026-12-01T04:05:10Z'; completed_success=$false
    native_completion_unproven=$true; mutation_authority=$false
    journal=@{
        present=$true; complete=$false; events=34
        last_event=@{
            sequence=34; phase='lifecycle/install'; status='end'
            utc_ms=[DateTimeOffset]::Parse('2026-12-01T04:05:08Z').ToUnixTimeMilliseconds()
        }
    }
}
$binding = $identity + @{
    role='native-msi-finish-stamp'; sequence=6; stage='wait'; status='enter'
    at_utc='2026-12-01T04:05:12Z'; collection_cutoff_utc='2026-12-01T04:12:00Z'
    request_sha256=$requestHash; launch_sha256=$launchHash
}
$wait = $identity + @{
    role='native-msi-observer-progress'; stage='finishWaitFirstProbe'; status='end'
    observed_utc='2026-12-01T04:05:15.800Z'; request_sha256=$requestHash; launch_sha256=$launchHash
    binding_unproven=$true; completed_success=$false; native_completion_unproven=$true
    mutation_authority=$false
}
$wrongAttempt = $wait.Clone()
$wrongAttempt.attempt = '1'
$wrongAttempt.stage = 'finishWaitReceipt'
$wrongLaunch = $wait.Clone()
$wrongLaunch.stage = 'finishWaitDigest'
$wrongLaunch.launch_sha256 = 'd' * 64
$progress = @{3=$binding; 4=$wait; 5=$wrongAttempt; 6=$wrongLaunch}
$accessed = [Collections.Generic.List[long]]::new()

function Get-ObservedRow($ObservedJobs = @()) {
    Get-P4kxMsiSummaryRow AMD64 $target $revision $run $attempt $url $ObservedJobs $artifacts {
        return $fixtureActivity
    } {
        return @{checkpoints=@(@{sequence=3;record=$checkpoint})}
    } {
        param($Artifact)
        $accessed.Add($Artifact.id)
        return $progress[[int]$Artifact.id]
    }
}

$row = Get-ObservedRow
$positions = @(
    $row.IndexOf('preamble/current-metadata/begin', [StringComparison]::Ordinal),
    $row.IndexOf('lifecycle/install/end', [StringComparison]::Ordinal),
    $row.IndexOf('04:05:15.800 UTC, finishWaitFirstProbe/end', [StringComparison]::Ordinal)
)
if ($positions[0] -lt 0 -or $positions[1] -le $positions[0] -or $positions[2] -le $positions[1]) {
    throw 'The verified heartbeat, original installer checkpoint and bound Wait observation must appear in runner-time order.'
}
if ($row -cnotmatch '/artifacts/4\)' -or $row -cmatch '/artifacts/(5|6)\)' -or
    ($accessed -join ',') -cne '3,5,6,4') {
    throw 'The exact Wait receipt must replace foreign or misbound later progress within the fixed read budget.'
}
$cancelled = @{
    name="Native Windows packages / Execute Windows packages / Execute native Windows packages ($target)"
    run_id=[long]$run; run_attempt=[int]$attempt; id=10L; status='completed'; conclusion='cancelled'
    started_at='2026-12-01T04:00:00Z'; completed_at='2026-12-01T04:07:42Z'
}
$observationGap = Get-ObservedRow @($cancelled)
if ($observationGap -cnotmatch '2 min without a newer verified observation before job ended' -or
    $observationGap -cmatch '3 min without a newer verified') {
    throw 'The post-observation interval must start at the later verified Wait observation.'
}

$fixtureActivity.observed_utc = '2026-12-01T04:05:18Z'
$row = Get-ObservedRow
$positions = @(
    $row.IndexOf('lifecycle/install/end', [StringComparison]::Ordinal),
    $row.IndexOf('finishWaitFirstProbe/end', [StringComparison]::Ordinal),
    $row.IndexOf('preamble/current-metadata/begin', [StringComparison]::Ordinal)
)
if ($positions[0] -lt 0 -or $positions[1] -le $positions[0] -or $positions[2] -le $positions[1]) {
    throw 'Observation ordering must follow runner UTC, independent of artifact type or publication order.'
}
$fixtureActivity.observed_utc = '2026-12-01T04:05:00Z'
$binding.request_sha256 = 'e' * 64
$accessed.Clear()
$row = Get-ObservedRow
if ($row -cmatch 'finishWaitFirstProbe|/artifacts/4\)' -or ($accessed -join ',') -cne '3') {
    throw 'A Wait binding inconsistent with the original checkpoint must not authorize displayed progress.'
}
$binding.request_sha256 = $requestHash
$wait.observed_utc = '2026-12-01T04:05:11Z'
$row = Get-ObservedRow
if ($row -cmatch 'finishWaitFirstProbe|/artifacts/4\)') {
    throw 'A worker timestamp before the bound Wait entry must not be displayed.'
}

$arm = 'aarch64-pc-windows-msvc'
$pending = $fixtureActivity.Clone()
$pending.target = $arm
$pending.request_status = 'pending'
$pending.request_sha256 = $null
$pending.activity_status = 'absent'
$pending.activity = $null
$armedCheckpoint = $checkpoint.Clone()
$armedCheckpoint.target = $arm
$armArtifacts = @($artifacts | Where-Object { $_.id -in @(1,2) } | ForEach-Object {
    $copy = $_.Clone()
    $copy.name = $copy.name.Replace($target, $arm)
    $copy
})
$row = Get-P4kxMsiSummaryRow ARM64 $arm $revision $run $attempt $url @() $armArtifacts {
    $pending
} {
    @{checkpoints=@(@{sequence=3;record=$armedCheckpoint})}
} {
    throw 'There is no Wait evidence in this fixture.'
}
if ($row -cnotmatch '04:05:00 UTC, change, request pending[^|]+04:05:08.000 UTC, lifecycle/install/end' -or
    $row -cmatch 'verified Wait phase') {
    throw 'A later ARM64 checkpoint must remain visible after a pre-request relay observation.'
}
