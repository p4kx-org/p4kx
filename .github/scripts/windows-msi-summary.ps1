function Get-P4kxMsiSummaryApiPages {
    param([string]$Path)

    $response = gh api --method GET --paginate --slurp $Path 2>$null
    if ($LASTEXITCODE -ne 0) { throw 'GitHub Actions metadata is unavailable.' }
    return ($response | ConvertFrom-Json -AsHashtable)
}

function Select-P4kxMsiSummaryArtifact {
    param($Artifacts, [long]$Run, [string]$NamePattern)

    $Artifacts | Where-Object {
        $_.workflow_run.id -eq $Run -and $_.expired -eq $false -and $_.id -is [long] -and $_.id -gt 0 -and
            $_.name -cmatch $NamePattern
    } | Sort-Object -Property name -Descending | Select-Object -First 1
}

function Read-P4kxMsiSummaryActivity {
    param([string]$Repository, [string]$Directory, $Artifact)

    if ($Artifact.size_in_bytes -lt 1 -or $Artifact.size_in_bytes -gt 16KB -or
        $Artifact.digest -isnot [string] -or $Artifact.digest -cnotmatch '^sha256:[0-9a-f]{64}\z') {
        return
    }

    $path = Join-Path $Directory ([guid]::NewGuid().ToString() + '.json')
    try {
        # The activity upload uses skipArchive, so the endpoint returns the original JSON bytes.
        gh api --method GET "repos/$Repository/actions/artifacts/$($Artifact.id)/zip" > $path 2>$null
        if ($LASTEXITCODE -ne 0 -or (Get-Item -LiteralPath $path).Length -ne $Artifact.size_in_bytes) { return }
        $digest = (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash
        if ($digest -ine $Artifact.digest.Substring(7)) { return }
        return (Get-Content -LiteralPath $path -Raw | ConvertFrom-Json -AsHashtable)
    } catch {
        return
    } finally {
        Remove-Item -LiteralPath $path -ErrorAction SilentlyContinue
    }
}

function ConvertTo-P4kxMsiSummaryActivity {
    param($Record, [string]$Revision, [string]$Run, [string]$Attempt, [string]$Target, [int]$Sequence)

    if ($null -eq $Record -or $Record.schema -ne 1 -or
        $Record.role -cne 'native-msi-lifecycle-diagnostic' -or
        $Record.revision -cne $Revision -or $Record.run -cne $Run -or
        $Record.attempt -cne $Attempt -or $Record.target -cne $Target -or
        $Record.sequence -ne $Sequence -or $Record.diagnostic_only -isnot [bool] -or
        !$Record.diagnostic_only -or $Record.native_completion_unproven -isnot [bool] -or
        !$Record.native_completion_unproven -or $Record.mutation_authority -isnot [bool] -or
        $Record.mutation_authority) {
        return
    }

    $timestamp = [DateTimeOffset]::MinValue
    if (![DateTimeOffset]::TryParse(
            [string]$Record.observed_utc, [Globalization.CultureInfo]::InvariantCulture,
            [Globalization.DateTimeStyles]::AssumeUniversal, [ref]$timestamp)) { return }
    $values = @($timestamp.UtcDateTime.ToString("yyyy-MM-dd HH:mm:ss 'UTC'", [Globalization.CultureInfo]::InvariantCulture))
    if ($Record.reason -is [string] -and $Record.reason -cin @('start', 'change', 'heartbeat')) { $values += $Record.reason }
    if ($Record.finish_relay_status -is [string] -and $Record.finish_relay_status -cin @('pending', 'active', 'finished', 'deadline', 'failed')) {
        $values += 'relay ' + $Record.finish_relay_status
    }

    $launch = $Record.finish_launch_activity
    if ($launch.status -ceq 'observed' -and
        $launch.last.stage -is [string] -and $launch.last.stage -cin @('finishLaunchBinding', 'finishLaunchProcess', 'finishLaunchReceipt') -and
        $launch.last.status -is [string] -and $launch.last.status -cin @('begin', 'end')) {
        $values += $launch.last.stage + '/' + $launch.last.status
    }

    $journal = $Record.activity.journal
    if ($Record.activity_status -ceq 'observed' -and $journal.status -ceq 'observed') {
        $event = $journal.last_event
        $runtime = '^runtime/(historical-upgrade|installed|repaired|rollback-restored|upgraded|native-replacement)(/(inventory|cli|mcp|gui|receipt|profile))?\z'
        $msiexec = '^msiexec/(pre-capture|start|wait|post-capture)\z'
        if ($event.phase -is [string] -and ($event.phase -cmatch $runtime -or $event.phase -cmatch $msiexec) -and
            $event.status -is [string] -and $event.status -cin @('begin', 'end', 'error')) {
            $values += $event.phase + '/' + $event.status
        }
        $operation = $Record.activity.engine.operation
        if ($operation -is [string] -and $operation -cin @(
                'legacy-calibration-install', 'legacy-calibration-uninstall', 'previous-install', 'rename-upgrade',
                'historical-uninstall', 'install', 'feature-noop', 'rollback-disabled', 'repair', 'rollback',
                'upgrade', 'downgrade-blocked', 'uninstall', 'wrong-cpu-rejected', 'amd64-compatibility-install',
                'same-version-native-replacement', 'same-version-amd64-replacement', 'replacement-uninstall')) {
            $values += 'MSI ' + $operation
        }
    }

    return ($values -join ', ')
}

function Get-P4kxMsiSummaryRow {
    param([string]$Cpu, [string]$Target, [string]$Revision, [string]$Run, [string]$Attempt,
          [string]$RunUrl, $Jobs, $Artifacts, [scriptblock]$ReadActivity)

    $jobName = "Native Windows packages / Execute Windows packages / Execute native Windows packages ($Target)"
    $job = @($Jobs | Where-Object {
        $_.name -ceq $jobName -and $_.run_id -eq [long]$Run -and $_.run_attempt -eq [int]$Attempt -and $_.id -is [long] -and $_.id -gt 0
    })
    $outcome = 'Unavailable for this attempt'
    $lastStep = '—'
    if ($job.Count -eq 1) {
        $job = $job[0]
        $conclusion = if ($job.status -ceq 'completed' -and
            $job.conclusion -cin @('success', 'failure', 'cancelled', 'timed_out', 'skipped', 'neutral', 'action_required', 'startup_failure', 'stale')) {
            $job.conclusion
        } else { 'Conclusion unavailable' }
        $outcome = "[$conclusion]($RunUrl/job/$($job.id))"
        $stepLabels = @{
            'Installer metadata, upgrade, downgrade, rollback, CPU replacement and preservation' = 'Launch lifecycle'
            'Finish the original native MSI lifecycle' = 'Finish lifecycle'
            'Upload final original MSI lifecycle evidence' = 'Upload final evidence'
            'Record executed release payload evidence' = 'Record execution evidence'
        }
        $step = $job.steps | Where-Object {
            $_.name -is [string] -and $stepLabels.ContainsKey($_.name) -and $_.status -cin @('in_progress', 'completed') -and
                $_.conclusion -cne 'skipped'
        } | Sort-Object -Property number -Descending | Select-Object -First 1
        if ($step) {
            $stepStatus = if ($step.conclusion -cin @('success', 'failure', 'cancelled', 'timed_out')) {
                $step.conclusion
            } else { $step.status }
            $lastStep = "$($stepLabels[$step.name]) ($stepStatus)"
        }
    }

    $suffix = "$Run-$Attempt-$Target"
    $activity = Select-P4kxMsiSummaryArtifact $Artifacts ([long]$Run) "^windows-msi-activity-$suffix-[0-9]{3}\.json\z"
    $observation = 'Unavailable'
    $links = @()
    if ($activity) {
        $sequence = [int]($activity.name.Substring($activity.name.Length - 8, 3))
        $links += "[Activity $sequence]($RunUrl/artifacts/$($activity.id))"
        $record = & $ReadActivity $activity
        $observation = ConvertTo-P4kxMsiSummaryActivity $record $Revision $Run $Attempt $Target $sequence
        if (!$observation) { $observation = 'Activity receipt unavailable or unverified' }
    }

    $evidenceNames = [ordered]@{
        'Outer Finish stamp' = "windows-msi-finish-relay-$suffix-0[1-9]\.json"
        'Launch observation' = "windows-msi-finish-relay-$suffix-launch-observation\.json"
        'Pre-Finish evidence' = "windows-msi-observer-$suffix-pre-finish"
        'Final evidence' = "windows-msi-observer-$suffix-final"
    }
    foreach ($entry in $evidenceNames.GetEnumerator()) {
        $artifact = Select-P4kxMsiSummaryArtifact $Artifacts ([long]$Run) ('^' + $entry.Value + '\z')
        if ($artifact) { $links += "[$($entry.Key)]($RunUrl/artifacts/$($artifact.id))" }
    }
    if ($links.Count -eq 0) { $links = @('—') }
    return "| $Cpu | $outcome | $lastStep | $observation | $($links -join ', ') |"
}

function Write-P4kxWindowsMsiSummary {
    $repository = $env:GITHUB_REPOSITORY
    $run = $env:GITHUB_RUN_ID
    $attempt = $env:GITHUB_RUN_ATTEMPT
    $revision = $env:GITHUB_SHA
    if ($repository -cnotmatch '^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+\z' -or
        $run -cnotmatch '^[1-9][0-9]{0,17}\z' -or $attempt -cnotmatch '^[1-9][0-9]{0,8}\z' -or
        $revision -cnotmatch '^[0-9a-f]{40}\z') { throw 'Current GitHub Actions identity is invalid.' }

    $summary = @(
        '## Native Windows MSI diagnostics', '',
        "Run $run, attempt $attempt. The native job conclusions govern package acceptance.", '',
        '| CPU | Native job | Last reported lifecycle step | Latest verified activity | Published evidence |',
        '| --- | --- | --- | --- | --- |'
    )
    $readActivity = { param($Artifact) Read-P4kxMsiSummaryActivity $repository $env:RUNNER_TEMP $Artifact }
    $base = "repos/$repository/actions/runs/$run"
    $jobs = @()
    $artifacts = @()
    try {
        $jobs = @(Get-P4kxMsiSummaryApiPages "$base/attempts/$attempt/jobs?per_page=100" |
            ForEach-Object { $_.jobs })
    } catch {
        Write-Warning 'Could not read exact native job metadata.'
    }
    try {
        $artifacts = @(Get-P4kxMsiSummaryApiPages "$base/artifacts?per_page=100" |
            ForEach-Object { $_.artifacts })
    } catch {
        Write-Warning 'Could not read published native artifact metadata.'
    }
    $runUrl = "https://github.com/$repository/actions/runs/$run"
    $summary += Get-P4kxMsiSummaryRow AMD64 x86_64-pc-windows-msvc $revision $run $attempt $runUrl $jobs $artifacts $readActivity
    $summary += Get-P4kxMsiSummaryRow ARM64 aarch64-pc-windows-msvc $revision $run $attempt $runUrl $jobs $artifacts $readActivity
    $summary | Add-Content -LiteralPath $env:GITHUB_STEP_SUMMARY -Encoding utf8NoBOM
}
