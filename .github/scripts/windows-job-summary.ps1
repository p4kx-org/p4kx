function Find-P4kxWindowsSummaryArtifacts {
    param($Artifacts, [long]$Run, [string]$NamePattern)

    $Artifacts | Where-Object {
        $_.workflow_run.id -eq $Run -and $_.expired -eq $false -and $_.id -is [long] -and $_.id -gt 0 -and
            $_.name -cmatch $NamePattern
    }
}

function Get-P4kxWindowsSummaryJob {
    param($Jobs, [string]$Name, [long]$Run, [int]$Attempt)

    $matches = @($Jobs | Where-Object {
        $_.name -ceq $Name -and $_.run_id -eq $Run -and $_.run_attempt -eq $Attempt -and $_.id -is [long] -and $_.id -gt 0
    })
    if ($matches.Count -eq 1) { return $matches[0] }
}

function Get-P4kxWindowsSummaryConclusion {
    param($Job)

    if ($Job.status -ceq 'completed' -and
        $Job.conclusion -cin @('success', 'failure', 'cancelled', 'timed_out', 'skipped', 'neutral', 'action_required', 'startup_failure', 'stale')) {
        return $Job.conclusion
    }
    return 'Conclusion unavailable'
}

function Format-P4kxWindowsSummaryStep {
    param($Steps, $Labels)

    $step = $Steps | Where-Object {
        $_.name -is [string] -and $Labels.ContainsKey($_.name) -and $_.status -cin @('in_progress', 'completed') -and
            $_.conclusion -cne 'skipped'
    } | Sort-Object -Property number -Descending | Select-Object -First 1
    if (!$step) { return '—' }
    $status = if ($step.conclusion -cin @('success', 'failure', 'cancelled', 'timed_out')) { $step.conclusion } else { $step.status }
    return "$($Labels[$step.name]) ($status)"
}

function Get-P4kxWindowsBuildSummaryRow {
    param([string]$Cpu, [string]$Target, [string]$Run, [string]$Attempt, [string]$RunUrl, $Jobs, $Artifacts)

    $job = Get-P4kxWindowsSummaryJob $Jobs "Native Windows packages / Build native Windows ($Target)" $Run $Attempt
    $outcome = 'Unavailable for this attempt'
    $lastStep = '—'
    if ($job) {
        $conclusion = Get-P4kxWindowsSummaryConclusion $job
        $outcome = "[$conclusion]($RunUrl/job/$($job.id))"
        $lastStep = Format-P4kxWindowsSummaryStep $job.steps @{
            'Publish native application build admission' = 'Publish build admission'
            'Build all shipped native release applications' = 'Cargo application build'
            'Write unencrypted synthetic runtime fixture' = 'Build runtime fixture'
            'Verify native software render execution' = 'Check native renderer'
            'Install pinned host packaging and target-analysis tools' = 'Install packaging tools'
            'Build the independent embedded helper with a static CRT' = 'Build MSI helper'
            'Architecture-specific portable ZIP and MSI payloads' = 'Assemble packages'
            'Per-target and per-binary SBOM including app-local runtime files' = 'Build SBOM'
        }
    }

    $suffix = "$Run-$Attempt-$Target"
    $links = @(foreach ($stage in 'Admission', 'Progress') {
        $name = "windows-build-diagnostics-$suffix-$($stage.ToLowerInvariant())"
        $artifact = Find-P4kxWindowsSummaryArtifacts $Artifacts ([long]$Run) ('^' + [regex]::Escape($name) + '\z') |
            Select-Object -First 1
        if ($artifact) { "[$stage]($RunUrl/artifacts/$($artifact.id))" }
    })
    if ($links.Count -eq 0) { $links = @('—') }
    return "| $Cpu | $outcome | $lastStep | $($links -join ', ') |"
}
