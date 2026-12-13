<#
.SYNOPSIS
Checks release packages by SHA-256 and submits unknown packages to VirusTotal.
.DESCRIPTION
Updates the Markdown report after each request. A required scan emits a receipt
only when every package has a complete report for its exact digest.
.PARAMETER TimeoutMinutes
Maximum time to poll each submitted analysis or known pending report.
.PARAMETER BudgetSeconds
Total scan budget including hash lookups, uploads, retries and waits.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string[]]$Path,
    [Parameter(Mandatory)][string]$NotePath,
    [string]$ApiKey = $env:VIRUSTOTAL_API_KEY,
    [ValidateRange(1,1440)][int]$TimeoutMinutes = 10,
    [ValidateRange(1,3600)][int]$PollSeconds = 30,
    [ValidateRange(0,86400)][int]$BudgetSeconds = 7800,
    [switch]$RequireComplete,
    [string]$EvidencePath,
    [string]$Version,
    [string]$Revision,
    [string]$RunId
)

$ErrorActionPreference = 'Stop'
$clock = [Diagnostics.Stopwatch]::StartNew()
. (Join-Path $PSScriptRoot 'release-scan-queue.ps1')
$handler = [Net.Http.HttpClientHandler]::new()
$handler.AllowAutoRedirect = $false
$client = [Net.Http.HttpClient]::new($handler)
try {
    $client.Timeout = [Threading.Timeout]::InfiniteTimeSpan
    $client.MaxResponseContentBufferSize = 32MB
    if ($ApiKey) {
        try { $client.DefaultRequestHeaders.Add('x-apikey', $ApiKey) }
        catch { throw 'Invalid scan credentials.' }
    }
    Invoke-P4kxReleaseScan -Path $Path -NotePath $NotePath -Client $client `
        -BudgetSeconds $BudgetSeconds -TimeoutMinutes $TimeoutMinutes -PollSeconds $PollSeconds `
        -RequireComplete:$RequireComplete -EvidencePath $EvidencePath -Version $Version -Revision $Revision -RunId $RunId `
        -Elapsed { $clock.Elapsed.TotalSeconds } -Wait { param($seconds) Start-Sleep -Seconds $seconds }
} finally {
    $client.Dispose()
}
