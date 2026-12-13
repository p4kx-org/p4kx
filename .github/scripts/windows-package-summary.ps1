# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'platform-contract.ps1')
. (Join-Path $PSScriptRoot 'windows-msi-summary.ps1')
. (Join-Path $PSScriptRoot 'windows-foreground-summary.ps1')

<#
.SYNOPSIS
Links only unexpired artifacts reported for this run, preserving ambiguity.
#>
function Format-P4kxWindowsEvidence {
    param($Artifacts, [long]$Run, [string]$Url, $Names, $Observation)
    $links = @(foreach ($label in $Names.Keys) {
        $pattern = '^' + [regex]::Escape($Names[$label]) + '\z'
        $found = @(Find-P4kxWindowsSummaryArtifacts $Artifacts $Run $pattern)
        if ($found.Count -gt 1) { "$label (ambiguous)" }
        elseif ($found.Count -eq 1) {
            $link = "[$label]($Url/artifacts/$($found[0].id))"
            if ($Observation -and $Names[$label] -ceq "windows-msi-return-$($Observation.suffix)") {
                $link += Format-P4kxForegroundSample $found[0] $Observation
            }
            $link
        }
    })
    if (!$links.Count) { return '—' }
    return ($links -join ', ')
}

<#
.SYNOPSIS
Links the highest unique snapshot sequence for one run, attempt, CPU and scenario.
#>
function Format-P4kxLatestMsiDiagnostic {
    param($Artifacts, [long]$Run, [string]$Url, [string]$Prefix, $Observation)
    $pattern = '^' + [regex]::Escape($Prefix) + '-(?!000)[0-9]{3}\z'
    $groups = Find-P4kxWindowsSummaryArtifacts $Artifacts $Run $pattern |
        Group-Object name | Sort-Object Name -Descending
    $ambiguous = $false
    foreach ($group in $groups) {
        if ($group.Count -ne 1) { $ambiguous = $true; continue }
        $sequence = $group.Name.Substring($Prefix.Length + 1)
        $link = "[Snapshot $sequence]($Url/artifacts/$($group.Group[0].id))"
        if ($ambiguous) { $link += ' (newer sequence ambiguous)' }
        if ($Observation) { $link += Format-P4kxForegroundSample $group.Group[0] $Observation ([int]$sequence) }
        return $link
    }
    if ($ambiguous) { return 'Ambiguous snapshots' }
    return '—'
}

<#
.SYNOPSIS
Formats only verified UTC bounds and leaves missing or reversed times explicit.
#>
function Format-P4kxWindowsInterval {
    param($Start, $End)
    $format = 'yyyy-MM-ddTHH:mm:ss.FFFFFFFZ'
    $from = if ($Start) { $Start.ToString($format, [Globalization.CultureInfo]::InvariantCulture) } else { 'start unavailable' }
    $to = if ($End -and (!$Start -or $End -ge $Start)) {
        $End.ToString($format, [Globalization.CultureInfo]::InvariantCulture)
    } else { 'end unavailable' }
    return "$from to $to"
}

<#
.SYNOPSIS
Reports the last started task and any failed or interrupted task before cleanup.
#>
function Format-P4kxWindowsPackageSteps {
    param($Steps, [string]$Url, [switch]$IncludeTimes)
    $active = @($Steps | Where-Object {
        $_.number -is [long] -and $_.number -gt 0 -and $_.status -cin @('completed','in_progress') -and
        $_.conclusion -cne 'skipped' -and $_.name -cnotmatch '^(?:Post |Complete job$)'
    } | Sort-Object number)
    if (!$active.Count) { return 'No started step reported' }
    $firstFailure = $active | Where-Object { $_.conclusion -cin @('failure','timed_out','cancelled') } | Select-Object -First 1
    $checkpoints = 'Run the native MSI lifecycle in the foreground', 'Verify both receipts and record the native release'
    $details = foreach ($step in $active) {
        if ($step.number -ne $active[-1].number -and $step.number -ne $firstFailure.number -and
            $step.name -cnotin $checkpoints) { continue }
        $name = if ($step.name -is [string] -and $step.name -cmatch '^[a-zA-Z0-9 _./@()#,+:-]{1,160}\z') {
            $step.name
        } else { "Step $($step.number)" }
        $status = Get-P4kxWindowsSummaryConclusion $step
        if ($step.status -ceq 'in_progress') { $status = 'reported running' }
        $start = ConvertFrom-P4kxMsiSummaryUtc $step.started_at
        $end = ConvertFrom-P4kxMsiSummaryUtc $step.completed_at
        if ($start -and $end -and $end -ge $start) { $status += ", $([math]::Floor(($end - $start).TotalSeconds))s" }
        $bounds = if ($IncludeTimes) { ' ' + (Format-P4kxWindowsInterval $start $end) }
        "[$name]($Url#step:$($step.number):1) ($status)$bounds"
    }
    return ($details -join ' · ')
}

<#
.SYNOPSIS
Keeps attempt-specific jobs and evidence separate from run-wide package links.
#>
function Get-P4kxWindowsPackageRows {
    param([string]$Target, [long]$Run, [int]$Attempt, [string]$Url, $Jobs, $Artifacts, $Clock)
    $prefix = 'Native Windows packages'
    $verify = "$prefix / Verify Windows ($Target)"
    $names = [ordered]@{
        Build="$prefix / Build native Windows ($Target)"
        Portable="$verify / Portable ($Target)"
        'MSI Path'="$verify / MSI Path ($Target)"
        'MSI Product'="$verify / MSI Product ($Target)"
        Controls="$verify / Controls ($Target)"
    }
    "### $Target"
    ''
    $runLinks = Format-P4kxWindowsEvidence $Artifacts $Run $Url ([ordered]@{
        Inputs="windows-build-$Target"; Package="release-$Target"
    })
    "Run-wide files (attempt unspecified) — $runLinks"
    ''
    '| Stage | Attempt | GitHub job | Reported steps | Attempt files | Latest diagnostic snapshot |'
    '| --- | --- | --- | --- | --- | --- |'
    foreach ($stage in $names.Keys) {
        $name = $names[$stage]
        $matching = @($Jobs | Where-Object {
            $_.name -ceq $name -and $_.run_id -eq $Run -and $_.run_attempt -is [long] -and
            $_.run_attempt -gt 0 -and $_.run_attempt -le $Attempt
        })
        $prior = $matching | Where-Object run_attempt -LT $Attempt | Sort-Object run_attempt -Descending | Select-Object -First 1
        $attempts = @($Attempt)
        if ($prior) { $attempts += $prior.run_attempt }
        foreach ($number in $attempts) {
            $when = if ($number -eq $Attempt) { "$number (current)" } else { "$number (previous)" }
            $diagnostic = '—'
            $job = Get-P4kxWindowsSummaryJob $matching $name $Run $number
            $observation = $null
            $evidence = switch ($stage) {
                Build { [ordered]@{Admission="windows-build-diagnostics-$Run-$number-$Target-admission"; Progress="windows-build-diagnostics-$Run-$number-$Target-progress"} }
                Portable { [ordered]@{Logs="windows-portable-logs-$number-$Target"; Receipt="windows-portable-$number-$Target"} }
                { $_ -cin 'MSI Path','MSI Product' } {
                    $scenario = $stage.Split(' ')[1]
                    $suffix = "$number-$Target-$scenario"
                    if ($job -and (Get-P4kxWindowsSummaryConclusion $job) -cnotin 'success','skipped') {
                        $observation = @{
                            run="$Run"; attempt="$number"; target=$Target; scenario=$scenario
                            revision=$env:GITHUB_SHA; suffix=$suffix; clock=$Clock
                        }
                    }
                    $diagnostic = Format-P4kxLatestMsiDiagnostic $Artifacts $Run $Url "windows-msi-progress-$suffix" $observation
                    [ordered]@{
                        Ready="windows-msi-ready-$suffix"
                        'Shell return (diagnostic)'="windows-msi-return-$suffix"
                        Evidence="windows-msi-foreground-$suffix"
                    }
                }
                Controls { @{Logs="windows-controls-$number-$Target"} }
            }
            $links = Format-P4kxWindowsEvidence $Artifacts $Run $Url $evidence $observation
            $result = 'No unique job reported'
            $steps = '—'
            if ($job) {
                $jobUrl = "$Url/job/$($job.id)"
                $status = Get-P4kxWindowsSummaryConclusion $job
                if ($job.status -cin @('queued','in_progress','waiting','pending')) { $status = $job.status }
                $result = "[$status]($jobUrl)"
                $interrupted = $status -cin @('failure','timed_out','cancelled','startup_failure','stale')
                if ($interrupted) {
                    $runner = if ($job.runner_id -is [long] -and $job.runner_id -gt 0) { $job.runner_id } else { 'unavailable' }
                    $start = ConvertFrom-P4kxMsiSummaryUtc $job.started_at
                    $end = ConvertFrom-P4kxMsiSummaryUtc $job.completed_at
                    $result += " · job $($job.id) · runner $runner · $(Format-P4kxWindowsInterval $start $end)"
                }
                $steps = Format-P4kxWindowsPackageSteps $job.steps $jobUrl -IncludeTimes:$interrupted
            }
            "| $stage | $when | $result | $steps | $links | $diagnostic |"
        }
    }
    ''
}

<#
.SYNOPSIS
Reports GitHub job and artifact metadata independently of the Windows hosts.
#>
function Write-P4kxWindowsPackageSummary {
    $repository = $env:GITHUB_REPOSITORY
    $run = $env:GITHUB_RUN_ID
    $attempt = $env:GITHUB_RUN_ATTEMPT
    if ($repository -cnotmatch '^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+\z' -or
        $run -cnotmatch '^[1-9][0-9]{0,17}\z' -or $attempt -cnotmatch '^[1-9][0-9]{0,8}\z') {
        throw 'Invalid Windows package summary identity.'
    }
    $base = "repos/$repository/actions/runs/$run"
    $url = "https://github.com/$repository/actions/runs/$run"
    $summary = @(
        '## Native Windows packages', '',
        "Run $run, attempt $attempt. Each stage shows the current attempt and its latest earlier job when available.",
        'Only GitHub reports job outcomes. An uploaded file or a last running step cannot establish completion or explain a lost host.', ''
    )
    $jobs = @()
    $artifacts = @()
    try {
        $jobs = @(Get-P4kxMsiSummaryApiPages "$base/jobs?filter=all&per_page=100" | ForEach-Object { $_.jobs })
    } catch {
        $summary += @('Job metadata unavailable. See the run log.', '')
    }
    try {
        $artifacts = @(Get-P4kxMsiSummaryApiPages "$base/artifacts?per_page=100" | ForEach-Object { $_.artifacts })
    } catch {
        $summary += @('Artifact metadata unavailable. See the run artifacts.', '')
    }
    $clock = [Diagnostics.Stopwatch]::StartNew()
    foreach ($platform in (Get-P4kxPlatformContract).targets | Where-Object os -CEQ 'windows') {
        $summary += Get-P4kxWindowsPackageRows $platform.target $run $attempt $url $jobs $artifacts $clock
    }
    $summary | Add-Content -LiteralPath $env:GITHUB_STEP_SUMMARY -Encoding utf8NoBOM
}
