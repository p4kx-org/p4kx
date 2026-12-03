function Format-P4kxComparisonTiming {
    param($Job, $Observed)

    $start = ConvertFrom-P4kxMsiSummaryUtc $Job.started_at
    $end = ConvertFrom-P4kxMsiSummaryUtc $Job.completed_at
    if (!$start -or !$end -or $end -lt $start) { return ', timing unavailable' }
    $elapsed = [long][Math]::Floor(($end - $start).TotalSeconds)
    if (!$Observed -or $Observed -lt $start -or $Observed -gt $end) { return ", job ${elapsed}s, gap unavailable" }
    $age = [long][Math]::Floor(($Observed - $start).TotalSeconds)
    $gap = [long][Math]::Floor(($end - $Observed).TotalSeconds)
    return ", job ${elapsed}s, last verified observation at +${age}s, gap ${gap}s"
}

function Read-P4kxSyncObservations {
    param($Identity, [string]$SourceRun, [string]$Directory, $Artifacts, [scriptblock]$ReadBytes)

    if (!$Directory) { return }
    $target = $Identity.target
    $attempt = $Identity.attempt
    $folder = Join-Path $Directory "msi-comparison-admission-$attempt-synchronous-$target"
    if (!(Test-Path -LiteralPath $folder -PathType Container)) { return }
    $tasks = @(Get-ChildItem -LiteralPath $folder -Recurse -File -Filter comparison-inputs.json)
    $inventories = @(Get-ChildItem -LiteralPath $folder -Recurse -File -Filter msi-comparison-inputs.json |
        Where-Object { $_.Directory.Name -ceq "windows-build-$target" })
    if ($tasks.Count -ne 1 -or $inventories.Count -ne 1) { return }

    $suffix = "$($Identity.run)-$attempt-$target"
    $patterns = @(
        "^msi-sync-$suffix-[0-9]{2}-[a-z-]{1,40}-(begin|end|error)\.json\z"
        "^msi-sync-activity-$suffix-[0-9]{3}\.json\z"
    )
    $candidates = @(foreach ($pattern in $patterns) {
        $recent = Find-P4kxWindowsSummaryArtifacts $Artifacts ([long]$Identity.run) $pattern |
            Sort-Object -Property name -Descending | Select-Object -First 3
        foreach ($artifact in $recent) {
            $bytes = & $ReadBytes $artifact
            if ($null -ne $bytes) {
                @{id=[string]$artifact.id; name=$artifact.name; bytes=[Convert]::ToBase64String($bytes)}
            }
        }
    })
    if (!$candidates.Count) { return }
    $request = @{
        task=$tasks[0].DirectoryName; inputs=$inventories[0].Directory.Parent.FullName
        workspace=[IO.Path]::GetFullPath((Join-Path $PSScriptRoot '../..'))
        identity=$Identity; producerRun=$SourceRun; candidates=$candidates
    }
    $verifier = Join-Path $PSScriptRoot '../actions/msi-sync-trace/summary.mjs'
    $observations = $request | ConvertTo-Json -Depth 5 -Compress | node $verifier
    if ($LASTEXITCODE -ne 0) { throw 'Synchronous observation verification failed.' }
    return ($observations | ConvertFrom-Json -AsHashtable -DateKind String -ErrorAction Stop)
}

function Get-P4kxSyncSummaryRow {
    param([string]$Cpu, $Job, $Identity, [string]$RunUrl, [string]$SourceRun, [string]$Directory,
          $Artifacts, [scriptblock]$ReadBytes)

    $outcome = 'Unavailable for this attempt'
    $step = '—'
    if ($Job) {
        $outcome = "[$(Get-P4kxWindowsSummaryConclusion $Job)]($RunUrl/job/$($Job.id))"
        $step = Format-P4kxWindowsSummaryStep $Job.steps @{
            'Publish common input identities before native execution' = 'Publish admission'
            'Start the source-bound synchronous checkpoint publisher' = 'Start marker publisher'
            'Execute the native MSI lifecycle synchronously' = 'Synchronous lifecycle'
            'Execute portable CLI, MCP and bounded GUI with isolated folders after MSI' = 'Portable runtime after MSI'
        }
    }
    $records = $null
    try { $records = Read-P4kxSyncObservations $Identity $SourceRun $Directory $Artifacts $ReadBytes }
    catch { Write-Warning "Could not bind the $Cpu synchronous observations to the downloaded admission." }

    $latest = $null
    $links = @()
    $observations = foreach ($kind in 'marker', 'activity') {
        $entry = if ($kind -eq 'marker') { $records.marker } else { $records.activities | Select-Object -First 1 }
        $at = ConvertFrom-P4kxMsiSummaryUtc $entry.at
        if (!$at) {
            "No verified $kind"
            continue
        }
        if (!$latest -or $at -gt $latest) { $latest = $at }
        $links += "[$kind]($RunUrl/artifacts/$($entry.id))"
        $time = $at.UtcDateTime.ToString('yyyy-MM-dd HH:mm:ss')
        if ($kind -eq 'marker') {
            "$time UTC $($entry.label)"
            continue
        }
        "Relay $time UTC $($entry.label)"
        $worker = $null
        foreach ($sample in $records.activities) {
            $observed = ConvertFrom-P4kxMsiSummaryUtc $sample.at
            if (!$observed) { continue }
            $worker = Format-P4kxMsiWorkerBoundary $sample.journal $observed $at
            if (!$worker) { continue }
            $worker
            if ($sample.id -ne $entry.id) { $links += "[Earlier worker event]($RunUrl/artifacts/$($sample.id))" }
            break
        }
        if (!$worker) { 'journal boundary unavailable' }
    }
    if (!$links.Count) { $links = @('—') }
    $detail = ($observations -join ', ') + (Format-P4kxComparisonTiming $Job $latest)
    return "| $Cpu synchronous | $outcome | $step | $detail | $($links -join ', ') |"
}
