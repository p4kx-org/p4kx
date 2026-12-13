function New-P4kxMsiSummaryClient {
    $client = [Net.Http.HttpClient]::new()
    try {
        $client.DefaultRequestHeaders.Authorization = [Net.Http.Headers.AuthenticationHeaderValue]::new('Bearer', $env:GH_TOKEN)
        $client.DefaultRequestHeaders.UserAgent.ParseAdd('p4kx-msi-summary')
        return $client
    } catch {
        $client.Dispose()
        throw
    }
}

function Get-P4kxMsiArtifactResponse {
    param($Client, [string]$Uri, [Threading.CancellationToken]$Cancellation)

    $completion = [Net.Http.HttpCompletionOption]::ResponseHeadersRead
    $response = $Client.GetAsync($Uri, $completion, $Cancellation).GetAwaiter().GetResult()
    if ([int]$response.StatusCode -notin @(500, 502, 503, 504)) { return $response }

    $response.Dispose()
    $retryDelayMilliseconds = 250
    if ($Cancellation.WaitHandle.WaitOne($retryDelayMilliseconds)) { $Cancellation.ThrowIfCancellationRequested() }
    return $Client.GetAsync($Uri, $completion, $Cancellation).GetAwaiter().GetResult()
}

function Read-P4kxMsiSummaryArtifactBytes {
    param([string]$Repository, $Artifact, [int]$MaximumBytes)

    $id = $Artifact.id
    if (!(Test-P4kxMsiSummaryNumber $id ([long]::MaxValue) 1)) {
        Write-Warning 'MSI artifact has an invalid identifier.'
        return
    }
    if (!(Test-P4kxMsiSummaryNumber $Artifact.size_in_bytes $MaximumBytes 1) -or
        $Artifact.digest -isnot [string] -or $Artifact.digest -cnotmatch '^sha256:[0-9a-f]{64}\z') {
        Write-Warning "MSI artifact $id has invalid size or digest metadata."
        return
    }

    $deadline = [Threading.CancellationTokenSource]::new([TimeSpan]::FromSeconds(8))
    $client = $null
    $response = $null
    $stream = $null
    try {
        $client = New-P4kxMsiSummaryClient
        $uri = "https://api.github.com/repos/$Repository/actions/artifacts/$id/zip"
        $response = Get-P4kxMsiArtifactResponse $client $uri $deadline.Token
        if (!$response.IsSuccessStatusCode) {
            Write-Warning "MSI artifact $id download failed with HTTP $([int]$response.StatusCode)."
            return
        }
        $stream = $response.Content.ReadAsStreamAsync($deadline.Token).GetAwaiter().GetResult()
        $bytes = [byte[]]::new([int]$Artifact.size_in_bytes)
        $length = 0
        while ($length -lt $bytes.Length) {
            $read = $stream.ReadAsync($bytes, $length, $bytes.Length - $length, $deadline.Token).GetAwaiter().GetResult()
            if ($read -eq 0) { break }
            $length += $read
        }
        $extra = [byte[]]::new(1)
        if ($length -ne $bytes.Length -or
            $stream.ReadAsync($extra, 0, 1, $deadline.Token).GetAwaiter().GetResult() -ne 0) {
            Write-Warning "MSI artifact $id failed the length check."
            return
        }
        $digest = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($bytes))
        if ($digest -ine $Artifact.digest.Substring(7)) {
            Write-Warning "MSI artifact $id failed the SHA-256 check."
            return
        }
        $deadline.Token.ThrowIfCancellationRequested()
        return ,$bytes
    } catch {
        if ($deadline.IsCancellationRequested) { Write-Warning "MSI artifact $id exceeded its download deadline." }
        else { Write-Warning "MSI artifact $id download failed." }
        return
    } finally {
        if ($stream) { $stream.Dispose() }
        if ($response) { $response.Dispose() }
        if ($client) { $client.Dispose() }
        $deadline.Dispose()
    }
}

function Read-P4kxMsiSummaryRecord {
    param([string]$Repository, $Artifact, [int]$MaximumBytes)

    $bytes = Read-P4kxMsiSummaryArtifactBytes $Repository $Artifact $MaximumBytes
    if ($null -eq $bytes) { return }
    try {
        $utf8 = [Text.UTF8Encoding]::new($false, $true)
        $record = $utf8.GetString($bytes) | ConvertFrom-Json -AsHashtable -NoEnumerate -DateKind String -ErrorAction Stop
    } catch {
        $record = $null
    }
    if ($record -isnot [Collections.IDictionary]) {
        Write-Warning "MSI artifact $($Artifact.id) has no readable JSON object."
        return
    }
    return $record
}
