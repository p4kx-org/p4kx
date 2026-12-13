# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

using namespace System.Net.Http
using namespace System.Threading
using namespace System.Threading.Tasks

class OfflineScanHandler : HttpMessageHandler {
    [scriptblock]$Reply

    [Task[HttpResponseMessage]] SendAsync([HttpRequestMessage]$Request, [CancellationToken]$Token) {
        if (!$Token.CanBeCanceled -or !$Request.Headers.Contains('x-apikey')) {
            throw 'Expected a bounded authenticated request.'
        }
        $result = & $this.Reply $Request
        if ($result -is [Exception]) { return [Task]::FromException[HttpResponseMessage]($result) }
        $response = [HttpResponseMessage]::new([Net.HttpStatusCode]$result.Status)
        if ($result.Retry) {
            $response.Headers.RetryAfter = [System.Net.Http.Headers.RetryConditionHeaderValue]::new([TimeSpan]::FromSeconds($result.Retry))
        }
        $envelope = if ($result.Error) { @{ error = $result.Error } } else { @{ data = $result.Data } }
        $json = $envelope | ConvertTo-Json -Depth 10 -Compress
        $response.Content = [StringContent]::new($json)
        return [Task]::FromResult($response)
    }
}

function Assert-OfflineUpload([HttpRequestMessage]$Request) {
    $body = $Request.Content
    if ($body -isnot [MultipartFormDataContent] -or
        $body.Headers.ContentType.ToString() -cnotmatch '\Amultipart/form-data; boundary=([A-Za-z0-9-]+)\z' -or
        $Request.Headers.Accept.ToString() -cne 'application/json') {
        throw 'Expected an interoperable multipart upload requesting a JSON response.'
    }
    $boundary = $Matches[1]
    $parts = @($body)
    if ($parts.Count -ne 1) { throw 'Expected one upload part.' }
    $name = $parts[0].Headers.ContentDisposition.FileName.Trim('"')
    $file = @($files | Where-Object { [IO.Path]::GetFileName($_) -ceq $name })
    if ($file.Count -ne 1) { throw 'Expected an exact release package basename.' }

    $header = "--$boundary`r`nContent-Disposition: form-data; name=`"file`"; filename=`"$name`"`r`nContent-Type: application/octet-stream`r`n`r`n"
    $footer = "`r`n--$boundary--`r`n"
    $length = (Get-Item -LiteralPath $file[0]).Length
    $wire = $body.ReadAsByteArrayAsync().GetAwaiter().GetResult()
    if ($body.Headers.ContentLength -ne $wire.Length -or $wire.Length -ne $header.Length + $length + $footer.Length -or
        [Text.Encoding]::ASCII.GetString($wire, 0, $header.Length) -cne $header -or
        [Text.Encoding]::ASCII.GetString($wire, $wire.Length - $footer.Length, $footer.Length) -cne $footer) {
        throw 'Malformed multipart headers, file length or closing delimiter.'
    }
    $payload = [IO.MemoryStream]::new($wire, $header.Length, $length, $false)
    try { $hash = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($payload)) }
    finally { $payload.Dispose() }
    if ($hash -cne (Get-FileHash -LiteralPath $file[0] -Algorithm SHA256).Hash) { throw 'Upload bytes changed.' }
}

function New-OfflineScanReply([HttpRequestMessage]$Request) {
    $uri = $Request.RequestUri
    $state.requests++
    $state.times.Add($state.now)
    $stats = @{ malicious = 1; suspicious = 0; undetected = 12; harmless = 1 }
    if ($Request.Method -eq [HttpMethod]::Post) {
        $state.uploads++
        Assert-OfflineUpload $Request
        if ($state.mode -eq 'upload-rejected') {
            return @{Status=400; Error=@{code=$state.errorCode; message='private-upload-token'}}
        }
        if ($state.mode -eq 'ambiguous') { return [HttpRequestException]::new('private-upload-token') }
        if ($state.mode -eq 'clock-upload') { $state.now += 100 }
        if ($state.mode -in 'slow-uploads','queued-slow') { $state.now += 250 }
        if ($state.mode -eq 'queued-slow') {
            return @{Status=200; Data=@{type='analysis'; id="analysis-$($state.uploads)"}}
        }
        return @{Status=200; Data=@{type='analysis'; id='private-analysis-id'}}
    }
    if ($uri.AbsolutePath.EndsWith('/upload_url')) {
        $state.tickets++
        $hostName = if ($state.mode -eq 'foreign-url') { 'untrusted.invalid' } else { 'www.virustotal.com' }
        return @{Status=200; Data="https://$hostName/private-upload-token"}
    }
    if ($uri.AbsolutePath.Contains('/analyses/')) {
        $state.polls++
        if ($state.mode -eq 'queued-slow') {
            $id = $uri.Segments[-1]
            $status = 'completed'
            if ($id -eq 'analysis-1') {
                $state.firstPolls.Add($state.now)
                if ($state.now -lt 780) { $status = 'queued' }
            }
            return @{Status=200; Data=@{type='analysis'; id=$id; attributes=@{status=$status}}}
        }
        if ($uri.Segments[-1] -cne 'private-analysis-id') { throw 'Unexpected analysis query.' }
        if ($state.mode -eq 'queued' -and $state.polls -eq 1) {
            return @{Status=200; Data=@{type='analysis'; id='private-analysis-id'; attributes=@{status='queued'}}}
        }
        $id = if ($state.mode -eq 'wrong-analysis') { 'foreign-analysis-id' } else { 'private-analysis-id' }
        return @{Status=200; Data=@{type='analysis'; id=$id; attributes=@{status='completed'}}}
    }
    $digest = $uri.Segments[-1]
    if ($digest -cnotin $digests) { throw 'Unexpected digest query.' }
    $visits = ++$state.lookups[$digest]
    $cold = $state.mode -in 'uploaded','upload-rejected','queued','wrong-analysis','late-report','ambiguous','clock-upload','foreign-url','all-cold','slow-uploads','queued-slow'
    if ($cold -and ($state.mode -in 'all-cold','slow-uploads','queued-slow' -or $digest -ceq $digests[-1])) {
        if ($visits -eq 1 -or ($state.mode -eq 'late-report' -and $visits -eq 2)) { return @{Status=404} }
        $state.confirmed++
    }
    if ($digest -ceq $digests[-1]) {
        switch ($state.mode) {
            'wrapped-attributes' { return @{Status=200; Data=@{type='file'; id=$digest; attributes=@(@{last_analysis_stats=$stats})}} }
            'wrong-hash' { $digest = 'f' * 64 }
            'pending' { $stats = @{ malicious = 0; suspicious = 0; undetected = 0; harmless = 0 } }
            'empty-pending' { if ($visits -eq 1) { $stats = @{} } }
            'partial-stats' { $stats.Remove('malicious') }
            'known-pending' { if ($visits -eq 1) { $stats = $null } }
            'transport' { return [HttpRequestException]::new('private-upload-token') }
            'invalid' { $stats.malicious = '1' }
            'clock-get' { $state.now += 100 }
            'transient' { if ($visits -eq 1) { return @{Status=503} } }
            'quota' { return @{Status=429; Retry=900} }
        }
    }
    if ($state.mode -eq 'denied') { return @{Status=401} }
    if ($state.mode -eq 'rate' -and $state.requests -eq 1) { return @{Status=429; Retry=75} }
    return @{Status=200; Data=@{type='file'; id=$digest; attributes=@{last_analysis_stats=$stats}}}
}

function Invoke-Scan([string]$Case, [string]$Key, [bool]$Required, [double]$Budget = 1800) {
    $state.requests = $state.uploads = $state.polls = $state.confirmed = $state.tickets = 0
    $state.now = 0.0
    $state.clockReads = 0
    $state.firstPolls = [Collections.Generic.List[double]]::new()
    $state.times = [Collections.Generic.List[double]]::new()
    $state.lookups = @{}
    $handler = [OfflineScanHandler]::new()
    $handler.Reply = { param($request) New-OfflineScanReply $request }
    $client = [HttpClient]::new($handler)
    try {
        if ($Key) { $client.DefaultRequestHeaders.Add('x-apikey', $Key) }
        $options = @{
            Path=$files; Client=$client; BudgetSeconds=$Budget; TimeoutMinutes=10; PollSeconds=30
            NotePath=(Join-Path $Directory "$Case.md"); RequireComplete=$Required
            EvidencePath=(Join-Path $Directory "$Case.json"); Version=$version; Revision=$revision; RunId=$runId
            Elapsed={ if (++$state.clockReads -gt 3000) { throw 'Queue made no bounded progress.' }; $state.now }
            Wait={ param($delay) if ($delay -le 0) { throw 'Expected positive wait.' }; $state.now += $delay }
        }
        Invoke-P4kxReleaseScan @options
    } finally {
        $client.Dispose()
    }
}
