# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'release-scan-evidence.ps1')
. (Join-Path $PSScriptRoot 'release-scan-http.ps1')

function Get-P4kxAnalysisCounts($Stats) {
    if ($null -eq $Stats) { return $null }
    if ($Stats -isnot [Collections.IDictionary]) { throw 'Invalid report.' }
    if ($Stats.psbase.Count -eq 0) { return $null }
    foreach ($name in 'malicious', 'suspicious', 'undetected', 'harmless') {
        $value = $Stats.$name
        if (!(Test-P4kxScanInteger $value) -or $value -gt [int]::MaxValue) { throw 'Invalid report.' }
    }
    $flagged = [long]$Stats.malicious + [long]$Stats.suspicious
    $engines = $flagged + [long]$Stats.undetected + [long]$Stats.harmless
    if ($engines -gt 0) { return @{ flagged = $flagged; engines = $engines } }
}

function New-P4kxScanPackage([string]$Path, [double]$Deadline) {
    $file = Get-Item -LiteralPath $Path -ErrorAction Stop
    if ($file.PSIsContainer -or $file.Length -le 0 -or $file.Name -cnotmatch '\A[A-Za-z0-9_.+-]+\z') {
        throw 'Expected a nonempty release package.'
    }
    $digest = (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
    $report = "https://www.virustotal.com/api/v3/files/$digest"
    @{
        File = $file; Digest = $digest; Report = $report; Uri = $report
        Phase = 'lookup'; Next = 0.0; Deadline = $Deadline; Retries = 0; Counts = $null
        Reason = 'waiting'
    }
}

function Set-P4kxPendingReport($Item, [double]$Now, [double]$Window, [int]$PollSeconds) {
    $Item.Deadline = [Math]::Min([double]$Item.Deadline, $Now + $Window)
    $Item.Next = $Now + $PollSeconds
    $Item.Reason = 'analysis pending'
}

function Set-P4kxScanResponse {
    param($Item, $Response, [double]$Now, [double]$Window, [int]$PollSeconds)
    $Item.Retries = 0
    $Item.Next = $Now
    $data = $Response.Data
    if ($Response.Status -eq 404) {
        if ($Item.Phase -eq 'lookup') {
            if ($Item.File.Length -gt 32MB) {
                $Item.Phase = 'upload-url'
                $Item.Uri = 'https://www.virustotal.com/api/v3/files/upload_url'
            } else {
                $Item.Phase = 'upload'
                $Item.Uri = 'https://www.virustotal.com/api/v3/files'
            }
            return
        }
        if ($Item.Phase -eq 'confirm') {
            Set-P4kxPendingReport $Item $Now $Window $PollSeconds
            return
        }
    }
    if ($Response.Status -lt 200 -or $Response.Status -ge 300) {
        $Item.Reason = if ($Response.Status) { "HTTP $($Response.Status)" } else { 'transport failure' }
        if ($Response.ErrorCode) { $Item.Reason += " $($Response.ErrorCode)" }
        $Item.Phase = 'failed'
        return
    }
    if ($Item.Phase -eq 'upload-url') {
        if ($data -isnot [string] -or !(Test-P4kxScanEndpoint ([uri]$data))) { throw 'Invalid upload endpoint.' }
        $Item.Phase = 'upload'
        $Item.Uri = $data
        return
    }
    if (!(Test-P4kxEvidenceObject $data) -or $data.type -isnot [string] -or
        $data.id -isnot [string] -or [string]::IsNullOrWhiteSpace($data.id)) { throw 'Invalid result.' }
    if ($null -ne $data.attributes -and !(Test-P4kxEvidenceObject $data.attributes)) { throw 'Invalid attributes.' }
    switch ($Item.Phase) {
        'upload' {
            if ($data.type -cne 'analysis') { throw 'Invalid analysis.' }
            $Item.Analysis = $data.id
            $Item.Uri = 'https://www.virustotal.com/api/v3/analyses/' + [uri]::EscapeDataString($data.id)
            $Item.Phase = 'poll'
            Set-P4kxPendingReport $Item $Now $Window $PollSeconds
        }
        'poll' {
            if ($data.type -cne 'analysis' -or $data.id -cne $Item.Analysis -or
                $data.attributes.status -isnot [string]) { throw 'Invalid analysis.' }
            if ($data.attributes.status -ceq 'completed') {
                $Item.Phase = 'confirm'
                $Item.Uri = $Item.Report
            } elseif ($data.attributes.status -cin 'queued','in-progress','in_progress') {
                Set-P4kxPendingReport $Item $Now $Window $PollSeconds
            } else {
                throw 'Invalid analysis status.'
            }
        }
        default {
            if ($data.type -cne 'file' -or $data.id -cne $Item.Digest) { throw 'Invalid file report.' }
            $Item.Counts = Get-P4kxAnalysisCounts $data.attributes.last_analysis_stats
            if ($Item.Counts) {
                $Item.Phase = 'done'
            } else {
                $Item.Phase = 'confirm'
                Set-P4kxPendingReport $Item $Now $Window $PollSeconds
            }
        }
    }
}

function Stop-P4kxPendingScans($Items, [string]$Reason) {
    foreach ($item in $Items) {
        $item.Phase = 'failed'
        $item.Reason = $Reason
    }
}

function Get-P4kxScanTurn($Active, [double]$Now, [double]$Cooldown, [double]$Spacing) {
    $wake = [double]::PositiveInfinity
    $reserved = [double]::PositiveInfinity
    $pendingFirst = @{ Expression = { $_.Phase -notin 'poll','confirm' } }
    foreach ($item in $Active | Sort-Object Deadline,$pendingFirst,Next -Stable) {
        $wake = [Math]::Min($wake, [double]$item.Deadline)
        $ready = [Math]::Max($Cooldown, [double]$item.Next)
        if ($ready -gt $Now) {
            $wake = [Math]::Min($wake, $ready)
            if ($item.Phase -in 'poll','confirm' -and $ready -lt $item.Deadline) {
                # Leave time to return to a pending report even if the next transfer times out.
                $reserved = [Math]::Min($reserved, [double]$item.Deadline)
            }
            continue
        }
        $limit = Get-P4kxScanRequestLimit ($item.Phase -eq 'upload')
        if ($Now + $limit + $Spacing -lt $reserved) { return @{ Choice = $item } }
    }
    return @{ Wake = $wake }
}

function Invoke-P4kxScanQueue {
    param(
        [array]$Items, [Net.Http.HttpClient]$Client, [string]$NotePath,
        [double]$Deadline, [int]$TimeoutMinutes, [int]$PollSeconds,
        [scriptblock]$Elapsed, [scriptblock]$Wait
    )
    $cooldown = 0.0
    $spacing = 0.0
    $maxRetries = 3
    $backoffSeconds = 30.0
    $throttledSpacing = 15.0
    while ($true) {
        $now = & $Elapsed
        foreach ($item in $Items) {
            if ($item.Phase -notin 'done','failed' -and $now -ge $item.Deadline) {
                $item.Phase = 'failed'
                $item.Reason = 'scan deadline reached'
            }
        }
        Write-P4kxScanNote @(Get-P4kxScanRows $Items) $NotePath
        $active = @($Items | Where-Object Phase -NotIn 'done','failed')
        if (!$active.Count) { return }
        $now = & $Elapsed
        $turn = Get-P4kxScanTurn $active $now $cooldown $spacing
        if (!$turn.Choice) {
            if ($turn.Wake -gt $now) { & $Wait ($turn.Wake - $now) }
            continue
        }
        $item = $turn.Choice
        $phase = $item.Phase
        Write-Host "Scan $($item.File.Name) phase=$phase attempt=$($item.Retries+1)"
        $upload = if ($phase -eq 'upload') { $item.File }
        $remaining = $item.Deadline - (& $Elapsed)
        if ($remaining -le 0) { continue }
        if ($upload -and $remaining -lt (Get-P4kxScanRequestLimit $true)) {
            $item.Phase = 'failed'
            $item.Reason = 'insufficient upload budget'
            continue
        }
        try {
            $response = Invoke-P4kxScanRequest $Client $item.Uri $upload $remaining
            $now = & $Elapsed
            $cooldown = $now + $spacing
            $status = $response.Status
            Write-Host ("Scan {0} HTTP={1} remaining_seconds={2}" -f $item.File.Name,$status,[Math]::Floor($Deadline - $now))
            if ($response.ErrorCode) { Write-Host "Scan $($item.File.Name) error_code=$($response.ErrorCode)" }
            if ($status -in 401,403) {
                Stop-P4kxPendingScans $active "access denied (HTTP $status)"
                continue
            }
            if ($now -ge $item.Deadline) { continue }
            if (!$status -or $status -in 408,429 -or $status -ge 500) {
                $delay = [Math]::Max([double]$response.RetryAfter, $backoffSeconds * [Math]::Pow(2, $item.Retries))
                if ($status -eq 429) {
                    $spacing = $throttledSpacing
                    $cooldown = $now + $delay
                    if ($cooldown -ge $Deadline) {
                        Stop-P4kxPendingScans $active 'rate limit exceeds remaining budget'
                        continue
                    }
                }
                # A failed POST may already have submitted the bytes.
                if (!$upload -and $item.Retries -lt $maxRetries) {
                    $item.Retries++
                    $item.Next = $now + $delay
                    $item.Reason = 'waiting to retry'
                    continue
                }
            }
            Set-P4kxScanResponse $item $response $now ($TimeoutMinutes * 60.0) $PollSeconds
        } catch {
            $item.Phase = 'failed'
            $item.Reason = "invalid $phase response"
        }
    }
}

function Get-P4kxScanRows($Items) {
    foreach ($item in $Items) {
        $row = [ordered]@{ name = $item.File.Name; sha256 = $item.Digest }
        if ($item.Phase -eq 'done') {
            $row.flagged = $item.Counts.flagged
            $row.engines = $item.Counts.engines
        } else {
            $row.pending = "$($item.Reason), $($item.Phase)"
        }
        $row
    }
}

function Invoke-P4kxReleaseScan {
    param(
        [string[]]$Path, [string]$NotePath, [Net.Http.HttpClient]$Client,
        [double]$BudgetSeconds, [int]$TimeoutMinutes, [int]$PollSeconds,
        [switch]$RequireComplete, [string]$EvidencePath, [string]$Version, [string]$Revision, [string]$RunId,
        [scriptblock]$Elapsed, [scriptblock]$Wait
    )
    if ($RequireComplete -and (!$EvidencePath -or !$Version -or
        $Revision -cnotmatch '\A(?:[0-9a-f]{40}|[0-9a-f]{64})\z' -or $RunId -cnotmatch '\A[1-9][0-9]*\z' -or
        (Test-Path -LiteralPath $EvidencePath))) {
        throw 'A required scan needs new evidence and exact release identity.'
    }
    Set-Content -LiteralPath $NotePath -Value "## Security check`n`nThe scan did not finish." -Encoding utf8NoBOM
    if (!$Client.DefaultRequestHeaders.Contains('x-apikey')) {
        Set-Content -LiteralPath $NotePath -Value "## Security check`n`nThe scan did not run because credentials were unavailable." -Encoding utf8NoBOM
        if ($RequireComplete) { throw 'Required VirusTotal scan is unavailable.' }
        return
    }
    $items = @($Path | ForEach-Object { New-P4kxScanPackage $_ $BudgetSeconds })
    Invoke-P4kxScanQueue $items $Client $NotePath $BudgetSeconds $TimeoutMinutes $PollSeconds $Elapsed $Wait
    $receipts = @(Get-P4kxScanRows $items)
    $pending = @($receipts | Where-Object pending)
    foreach ($row in $pending) { Write-Warning "$($row.name) scan incomplete ($($row.pending))." }
    if ($RequireComplete) {
        if ($pending.Count -or !$receipts.Count -or $receipts.Count -ne $Path.Count) {
            throw 'Required VirusTotal reports are missing or pending. See the scan notes.'
        }
        $evidence = [ordered]@{
            schema = 1; version = $Version; revision = $Revision; run_id = $RunId; rows = $receipts
        }
        $evidence | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath $EvidencePath -Encoding utf8NoBOM
    }
}
