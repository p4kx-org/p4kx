. (Join-Path $PSScriptRoot 'windows-msi-summary.ps1')
$ErrorActionPreference = 'Stop'

function New-DownloadFixture([int[]]$Statuses, [byte[]]$Bytes) {
    $fixture = [pscustomobject]@{
        statuses=$Statuses; bytes=$Bytes; tokens=[Collections.Generic.List[Threading.CancellationToken]]::new()
        cancel=$null; disposed=$false
    }
    $fixture | Add-Member ScriptMethod Dispose { $this.disposed = $true }
    $fixture | Add-Member ScriptMethod GetAsync {
        param($Uri, $Completion, $Token)
        $index = $this.tokens.Count
        $this.tokens.Add($Token)
        if ($Completion -ne [Net.Http.HttpCompletionOption]::ResponseHeadersRead -or !$Token.CanBeCanceled) {
            throw 'Expected streaming under a deadline.'
        }
        if ($index -ge $this.statuses.Count) { throw 'Unexpected request.' }
        $status = $this.statuses[$index]
        if (!$status) { throw "PRIVATE exception $Uri" }
        $response = [Net.Http.HttpResponseMessage]::new([Net.HttpStatusCode]$status)
        $response.ReasonPhrase = 'PRIVATE status text'
        $response.Headers.Add('X-Diagnostic', 'PRIVATE header')
        $response.Content = [Net.Http.ByteArrayContent]::new($this.bytes)
        if ($this.cancel) { $this.cancel.Cancel() }
        return [Threading.Tasks.Task]::FromResult($response)
    }
    return $fixture
}

function New-P4kxMsiSummaryClient { return $script:fixture }

function New-DownloadMetadata([byte[]]$Bytes) {
    $hash = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($Bytes)).ToLowerInvariant()
    return @{id=123L; size_in_bytes=$Bytes.Length; digest="sha256:$hash"}
}

$wire = [Text.Encoding]::UTF8.GetBytes('{"value":1}')
$metadata = New-DownloadMetadata $wire
$repository = 'PRIVATE/repository'
foreach ($status in 500, 502, 503, 504) {
    $script:fixture = New-DownloadFixture @($status, 200) $wire
    $result = @(Read-P4kxMsiSummaryRecord $repository $metadata $wire.Length 3>&1)
    if ($result.Count -ne 1 -or $result[0].value -ne 1 -or !$fixture.disposed -or
        $fixture.tokens.Count -ne 2 -or !$fixture.tokens[0].Equals($fixture.tokens[1])) {
        throw 'A transient response must recover silently under the original token and exact byte cap.'
    }
}

function Assert-RejectedDownload($Metadata, [int[]]$Statuses, [byte[]]$Bytes, [int]$Calls, [string]$Expected) {
    $script:fixture = New-DownloadFixture $Statuses $Bytes
    $result = @(Read-P4kxMsiSummaryArtifactBytes $repository $Metadata $wire.Length 3>&1)
    if ($fixture.tokens.Count -ne $Calls -or $fixture.disposed -ne ($Calls -gt 0) -or
        $result.Count -ne 1 -or $result[0] -isnot [Management.Automation.WarningRecord] -or
        $result[0].Message -cne "MSI artifact $Expected") {
        throw "Expected only the fixed warning for $Expected after $Calls requests."
    }
}

$private = [Text.Encoding]::UTF8.GetBytes('PRIVATE')
Assert-RejectedDownload $metadata @(503,502,200) $private 2 '123 download failed with HTTP 502.'
Assert-RejectedDownload $metadata @(404,200) $private 1 '123 download failed with HTTP 404.'
Assert-RejectedDownload $metadata @(501,200) $private 1 '123 download failed with HTTP 501.'
Assert-RejectedDownload $metadata @(0,200) $private 1 '123 download failed.'
Assert-RejectedDownload $metadata @(200) $private 1 '123 failed the length check.'
Assert-RejectedDownload $metadata @(200) ($wire + $private) 1 '123 failed the length check.'
$wrong = $wire.Clone()
$wrong[0] = 0
Assert-RejectedDownload $metadata @(502,200) $wrong 2 '123 failed the SHA-256 check.'
$invalid = $metadata.Clone()
$invalid.size_in_bytes++
Assert-RejectedDownload $invalid @(200) $wire 0 '123 has invalid size or digest metadata.'
$invalid = $metadata.Clone()
$invalid.digest = 'PRIVATE digest'
Assert-RejectedDownload $invalid @(200) $wire 0 '123 has invalid size or digest metadata.'
$invalid.id = 'PRIVATE identifier'
Assert-RejectedDownload $invalid @(200) $wire 0 'has an invalid identifier.'

foreach ($invalidJson in 'PRIVATE', 'null', '[{"value":1}]') {
    $badJson = [Text.Encoding]::UTF8.GetBytes($invalidJson)
    $script:fixture = New-DownloadFixture @(200) $badJson
    $warning = @(Read-P4kxMsiSummaryRecord $repository (New-DownloadMetadata $badJson) 16KB 3>&1)
    if ($warning.Count -ne 1 -or $warning[0].Message -cne 'MSI artifact 123 has no readable JSON object.') {
        throw 'An unreadable JSON object must emit only a fixed warning.'
    }
}
$malformed = New-DownloadMetadata $private
$script:fixture = New-DownloadFixture @(200) $private
$warning = @(Read-P4kxMsiSummaryPreFinishEvidence $repository $malformed 3>&1)
if ($warning.Count -ne 1 -or $warning[0].Message -cne 'MSI artifact 123 has no readable pre-Finish evidence.') {
    throw 'Malformed pre-Finish evidence must emit only a fixed warning.'
}

$script:fixture = New-DownloadFixture @(503,200) $wire
$cancel = [Threading.CancellationTokenSource]::new()
try {
    $fixture.cancel = $cancel
    $expired = $false
    try { Get-P4kxMsiArtifactResponse $fixture 'PRIVATE' $cancel.Token }
    catch [OperationCanceledException] { $expired = $true }
    if (!$expired -or $fixture.tokens.Count -ne 1) { throw 'An expired deadline must prevent a second request.' }
} finally { $cancel.Dispose() }

$revision = 'a' * 40
$target = 'x86_64-pc-windows-msvc'
$record = @{
    schema=1; role='native-msi-lifecycle-diagnostic'; revision=$revision; run='123'; attempt='2'; target=$target
    sequence=1; observed_utc='2026-12-01T04:05:06Z'; reason='heartbeat'; request_status='pending'
    diagnostic_only=$true; native_completion_unproven=$true; mutation_authority=$false
}
$payload = [Text.Encoding]::UTF8.GetBytes(($record | ConvertTo-Json -Compress))
$artifacts = @(foreach ($sequence in 1,2) {
    $item = New-DownloadMetadata $payload
    $item.id = [long]$sequence
    $item.name = 'windows-msi-activity-123-2-{0}-{1:d3}.json' -f $target, $sequence
    $item.workflow_run = @{id=123L}
    $item.expired = $false
    $item
})
$job = @{
    name="Native Windows packages / Execute Windows packages / Execute native Windows packages ($target)"
    run_id=123L; run_attempt=2; id=100L; status='completed'; conclusion='cancelled'
}
$report = @(Get-P4kxMsiSummaryRow AMD64 $target $revision '123' '2' 'fixture' @($job) $artifacts {
    param($Artifact)
    $script:fixture = if ($Artifact.id -eq 2) { New-DownloadFixture @(503,503) $private }
                      else { New-DownloadFixture @(200) $payload }
    Read-P4kxMsiSummaryRecord $repository $Artifact 16KB
} 3>&1)
if ($report.Count -ne 2 -or $report[0].Message -cne 'MSI artifact 2 download failed with HTTP 503.' -or
    !$report[1].Contains('[cancelled](fixture/job/100)') -or !$report[1].Contains('[Activity 1](fixture/artifacts/1)') -or
    $report[1].Contains('fixture/artifacts/2')) {
    throw 'A failed transfer must leave the job conclusion and earlier verified evidence available.'
}

'PASS: bounded MSI artifact retry, shared cancellation, exact bytes, source fallback and fixed warnings.'
