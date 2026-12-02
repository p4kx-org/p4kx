. (Join-Path $PSScriptRoot 'windows-msi-summary.ps1')
$ErrorActionPreference = 'Stop'

$run = '123'
$attempt = '2'
$revision = 'a' * 40
$target = 'aarch64-pc-windows-msvc'
$url = "https://github.com/p4kx-org/p4kx/actions/runs/$run"
$identity = @{schema=1;sequence=3;run=$run;attempt=$attempt;target=$target;revision=$revision
    request_sha256='f' * 64;native_completion_unproven=$true;completed_success=$false;mutation_authority=$false}
$original = @{schema=1;target=$target;process_arch='Arm64';id=23;parent=1;elapsed_ms=1000
    phase='runtime/installed';status='end';sequence=109
    utc_ms=[DateTimeOffset]::Parse('2026-12-01T04:05:08.686Z').ToUnixTimeMilliseconds()}
$leaf = $original.Clone()
$leaf.id = 55
$leaf.parent = 23
$leaf.phase = 'runtime/installed/profile'
$leaf.sequence = 108
$leaf.utc_ms--
$checkpoint = $identity + @{role='native-msi-observer-checkpoint';mode='Lifecycle'
    observed_utc='2026-12-01T04:05:06.700Z'; original_install_phase='reached'
    journal=@{present=$true;complete=$true;events=52;last_event=@{sequence=52
        phase='runtime/installed/inventory/binaries';status='begin'
        utc_ms=[DateTimeOffset]::Parse('2026-12-01T04:05:06.600Z').ToUnixTimeMilliseconds()}}}
$checkpointWire = $checkpoint | ConvertTo-Json -Compress -Depth 6
$checkpointDigest = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData(
    [Text.Encoding]::UTF8.GetBytes($checkpointWire))).ToLowerInvariant()
$supplement = $identity + @{role='native-msi-installed-runtime-observation';checkpoint_sha256=$checkpointDigest
    observed_utc='2026-12-01T04:05:08.869Z';journal_events=115;runtime=$original;last_leaf=$leaf}

function New-TerminalSummaryZip($Record, [string]$Anchor = $checkpointWire) {
    $stream = [IO.MemoryStream]::new()
    $archive = [IO.Compression.ZipArchive]::new($stream,[IO.Compression.ZipArchiveMode]::Create,$true)
    try {
        $entries = [ordered]@{
            'checkpoints/03/checkpoint.json'=$Anchor
            'checkpoints/03/installed-runtime.json'=($Record | ConvertTo-Json -Compress -Depth 6)
        }
        foreach ($entry in $entries.GetEnumerator()) {
            $part = $archive.CreateEntry($entry.Key).Open()
            try { $part.Write([Text.Encoding]::UTF8.GetBytes($entry.Value)) }
            finally { $part.Dispose() }
        }
        $archive.Dispose()
        return ,$stream.ToArray()
    } finally {
        $archive.Dispose()
        $stream.Dispose()
    }
}

$preFinish = ConvertFrom-P4kxMsiSummaryPreFinishArchive (New-TerminalSummaryZip $supplement)
$uploadStep = @{number=25;name='Upload original MSI phase diagnostics before Finish'
    status='in_progress';conclusion=$null;started_at='2026-12-01T04:05:09Z';completed_at=$null}
$finish = @{number=26;name='Finish the original native MSI lifecycle'
    status='pending';conclusion=$null;started_at=$null;completed_at=$null}
$launch = @{number=20;name='Installer metadata, upgrade, downgrade, rollback, CPU replacement and preservation'
    status='completed';conclusion='success'}
$job = @{name="Native Windows packages / Execute Windows packages / Execute native Windows packages ($target)"
    run_id=123L;run_attempt=2;id=10L;status='completed';conclusion='cancelled'
    started_at='2026-12-01T04:02:00Z';completed_at='2026-12-01T04:57:00Z'
    steps=@($launch,$uploadStep,$finish)}
$artifact = @{id=100L;name="windows-msi-observer-$run-$attempt-$target-pre-finish"
    expired=$false;workflow_run=@{id=123L};created_at='2026-12-01T04:05:10Z'}

$row = Get-P4kxMsiSummaryRow ARM64 $target $revision $run $attempt $url @($job) @($artifact) {} { $preFinish }
if ($row -cnotmatch 'Upload pre-Finish evidence \(in_progress\)' -or
    $row -cnotmatch 'Pre-Finish ZIP published; upload step has no recorded completion' -or
    $row -cnotmatch 'Installed runtime 2026-12-01 04:05:08\.686 UTC, runtime/installed/end, runtime/installed/profile/end' -or
    $row -cnotmatch 'No final evidence' -or $row -cmatch 'Launch lifecycle \(success\)') {
    throw 'The terminal summary misidentified the active upload or omitted the original installed runtime.'
}

$noReceipt = Get-P4kxMsiSummaryRow ARM64 $target $revision $run $attempt $url @($job) @($artifact) {} {}
if ($noReceipt -cnotmatch 'Upload pre-Finish evidence \(in_progress\)' -or $noReceipt -cmatch 'ZIP published|Installed runtime') {
    throw 'Unverified archive metadata must not become a verified timeline observation.'
}

$artifact.created_at = '2026-12-01T04:05:08Z'
$priorPublication = Get-P4kxMsiSummaryRow ARM64 $target $revision $run $attempt $url @($job) @($artifact) {} { $preFinish }
if ($priorPublication -cmatch 'upload step has no recorded completion' -or
    $priorPublication -cnotmatch 'Installed runtime 2026-12-01') {
    throw 'Archive publication before the active step cannot be identified as the step publication.'
}

$delay = @{number=24;name='Defer the outer MSI Finish wait for manual diagnosis';status='in_progress';conclusion=$null}
$job.steps = @($launch,$delay,$finish)
$deferred = Get-P4kxMsiSummaryRow ARM64 $target $revision $run $attempt $url @($job) @() {}
if ($deferred -cnotmatch 'Defer Finish \(in_progress\)' -or $deferred -cmatch 'Upload pre-Finish evidence|Finish lifecycle') {
    throw 'An active manual Delay must remain independent of the later upload and outer Finish.'
}

foreach ($invalid in @(
    @{revision='b' * 40}, @{target='x86_64-pc-windows-msvc'}, @{request_sha256='c' * 64},
    @{checkpoint_sha256='d' * 64}, @{completed_success=$true}, @{mutation_authority=$true},
    @{native_completion_unproven=$false}, @{journal_events=51}, @{observed_utc='2026-12-01T04:05:01Z'},
    @{runtime=($original + @{evil='PRIVATE'})}
)) {
    $altered = $supplement.Clone()
    foreach ($key in $invalid.Keys) { $altered[$key]=$invalid[$key] }
    $malformed = ConvertFrom-P4kxMsiSummaryPreFinishArchive (New-TerminalSummaryZip $altered)
    $observations = @(Get-P4kxMsiSummaryPreFinishObservations $malformed $revision $run $attempt $target)
    if ($observations.Count -ne 1 -or $observations[0].text -notmatch 'Pre-Finish checkpoint') {
        throw 'A malformed supplement must neither replace the original checkpoint nor supply an observation.'
    }
}

$tampered = ConvertFrom-P4kxMsiSummaryPreFinishArchive (New-TerminalSummaryZip $supplement "$checkpointWire ")
if (@(Get-P4kxMsiSummaryPreFinishObservations $tampered $revision $run $attempt $target).Count -ne 1) {
    throw 'The byte-exact checkpoint digest did not protect the supplement binding.'
}
