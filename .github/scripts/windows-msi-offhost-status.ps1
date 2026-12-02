#Requires -Version 7.5
# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

function New-P4kxMsiOffhostStatusSummary {
    param(
        [Parameter(Mandatory)][ValidatePattern('\A[0-9]{1,20}\z')][string] $RunId,
        [Parameter(Mandatory)][ValidatePattern('\A[0-9]{1,10}\z')][string] $Attempt,
        [Parameter(Mandatory)][ValidatePattern('\A[a-f0-9]{40}\z')][string] $Revision,
        [AllowEmptyCollection()][Collections.IDictionary[]] $Statuses = @(),
        [bool] $PageLimitReached = $false
    )

    $channels = [ordered]@{}
    $ids = [Collections.Generic.HashSet[long]]::new()
    $url = "https://github.com/p4kx-org/p4kx/actions/runs/$RunId"
    $payload = '\Av1 seq=(?<sequence>[1-9][0-9]?) c=(?<control>[uratx]) j=(?<journal>[uratx]) n=(?<count>0|[1-9][0-9]{0,3}) e=(?<event>[ubex]) w=(?<worker>[ubex])\z'
    foreach ($target in 'x86_64-pc-windows-msvc','aarch64-pc-windows-msvc') {
        $context = "p4kx-msi-diagnostic/$RunId/$Attempt/$target"
        $points = [Collections.Generic.SortedDictionary[int,object]]::new()
        foreach ($status in $Statuses) {
            if ($status.context -cne $context) { continue }
            if ($status.state -cne 'pending' -or $status.target_url -cne $url -or
                $status.creator.login -cne 'github-actions[bot]' -or
                $status.id -isnot [long] -or $status.id -le 0 -or !$ids.Add($status.id) -or
                $status.created_at -cnotmatch '\A\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ\z') {
                throw "A status for $target lacks its expected service identity."
            }
            $at = [DateTimeOffset]::Parse($status.created_at, [Globalization.CultureInfo]::InvariantCulture)
            if ($status.description -ceq 'v1 seq=0 admitted') {
                $seq = 0
                $point = [ordered]@{ sequence=0; serverTimeUtc=$at.ToString('o'); statusId=$status.id }
            } else {
                $match = [regex]::Match($status.description, $payload)
                if (!$match.Success) { throw "A status for $target has an invalid payload." }
                $seq = [int]$match.Groups['sequence'].Value
                $journal = $match.Groups['journal'].Value
                $count = [int]$match.Groups['count'].Value
                $event = $match.Groups['event'].Value
                $worker = $match.Groups['worker'].Value
                if ($seq -gt 70 -or $count -gt 2048 -or ($journal -cne 'r' -and $count -ne 0) -or
                    ($count -eq 0 -and ($event -cne 'u' -or $worker -cne 'u'))) {
                    throw "A status for $target exceeds the diagnostic bounds."
                }
                $point = [ordered]@{
                    sequence=$seq; serverTimeUtc=$at.ToString('o'); statusId=$status.id
                    control=$match.Groups['control'].Value; journal=$journal
                    journalEvents=$count; event=$event; worker=$worker
                }
            }
            if ($points.ContainsKey($seq)) { throw "A status for $target repeated sequence $seq." }
            $points.Add($seq,$point)
        }
        $admitted = $points.ContainsKey(0)
        $previousTime = [DateTimeOffset]::MinValue
        foreach ($point in $points.Values) {
            $recorded = [DateTimeOffset]$point.serverTimeUtc
            if ($recorded -lt $previousTime) { throw "A status for $target moved backward in service time." }
            $previousTime = $recorded
        }
        $channels[$target] = [ordered]@{ admitted=$admitted; points=@($points.Values) }
    }
    return [ordered]@{
        schema=1; repository='p4kx-org/p4kx'; revision=$Revision
        runId=$RunId; attempt=$Attempt; pageLimitReached=$PageLimitReached
        channels=$channels
    }
}

function Write-P4kxMsiOffhostStatusSummary {
    param([Parameter(Mandatory)][string] $Output)

    if ($env:GITHUB_REPOSITORY -cne 'p4kx-org/p4kx' -or $env:GITHUB_EVENT_NAME -cne 'workflow_dispatch' -or
        $env:GITHUB_REF -cne 'refs/heads/codex/msi-offhost-diagnostic' -or
        $env:GITHUB_SHA -cnotmatch '\A[a-f0-9]{40}\z' -or $env:GITHUB_RUN_ID -cnotmatch '\A[0-9]{1,20}\z' -or
        $env:GITHUB_RUN_ATTEMPT -cnotmatch '\A[0-9]{1,10}\z') {
        throw 'Status collection requires the explicit diagnostic branch dispatch.'
    }

    $statuses = [Collections.Generic.List[Collections.IDictionary]]::new()
    $pageLimitReached = $true
    for ($page = 1; $page -le 4; $page++) {
        $endpoint = "repos/p4kx-org/p4kx/commits/$($env:GITHUB_SHA)/statuses?per_page=100&page=$page"
        $response = gh api --method GET $endpoint
        if ($LASTEXITCODE -ne 0) { throw 'Reading independent MSI status pulses failed.' }
        $rows = @(($response -join [Environment]::NewLine) | ConvertFrom-Json -AsHashtable -DateKind String)
        foreach ($row in $rows) { $statuses.Add($row) }
        if ($rows.Count -lt 100) {
            $pageLimitReached = $false
            break
        }
    }

    $summaryInput = @{
        RunId=$env:GITHUB_RUN_ID; Attempt=$env:GITHUB_RUN_ATTEMPT; Revision=$env:GITHUB_SHA
        Statuses=$statuses.ToArray(); PageLimitReached=$pageLimitReached
    }
    $summary = New-P4kxMsiOffhostStatusSummary @summaryInput
    $summary | ConvertTo-Json -Depth 7 | Set-Content -LiteralPath $Output -Encoding utf8NoBOM
    foreach ($target in $summary.channels.Keys) {
        $channel = $summary.channels[$target]
        $last = $channel.points | Select-Object -Last 1
        if ($last) {
            Write-Host "$target admission=$($channel.admitted) observations=$($channel.points.Count) lastSequence=$($last.sequence) lastServiceTime=$($last.serverTimeUtc)"
        } else {
            Write-Host "$target has no status observations."
        }
    }
    if ($pageLimitReached) { Write-Warning 'Commit status collection reached its page bound.' }
}
