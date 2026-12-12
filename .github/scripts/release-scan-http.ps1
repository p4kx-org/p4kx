# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

$ErrorActionPreference = 'Stop'

function Test-P4kxScanEndpoint([uri]$Uri) {
    $Uri.IsAbsoluteUri -and $Uri.Scheme -ceq 'https' -and $Uri.IsDefaultPort -and
        !$Uri.UserInfo -and ($Uri.IdnHost -eq 'virustotal.com' -or $Uri.IdnHost.EndsWith('.virustotal.com', [StringComparison]::OrdinalIgnoreCase))
}

function Get-P4kxRetryDelay($RetryAfter) {
    if (!$RetryAfter) { return 0.0 }
    if ($null -ne $RetryAfter.Delta) { return $RetryAfter.Delta.TotalSeconds }
    [Math]::Max(0.0, ($RetryAfter.Date - [DateTimeOffset]::UtcNow).TotalSeconds)
}

function Get-P4kxScanRequestLimit([bool]$Upload) {
    if ($Upload) { return 300.0 }
    return 120.0
}

function Invoke-P4kxScanRequest {
    param(
        [Net.Http.HttpClient]$Client, [uri]$Uri, [IO.FileInfo]$Upload, [double]$Remaining
    )
    if (!(Test-P4kxScanEndpoint $Uri)) { throw 'Untrusted scan endpoint.' }
    $method = if ($Upload) { [Net.Http.HttpMethod]::Post } else { [Net.Http.HttpMethod]::Get }
    $limit = Get-P4kxScanRequestLimit ($null -ne $Upload)
    if ($Upload -and $Remaining -lt $limit) { throw 'Insufficient time for a complete upload attempt.' }
    $timeout = [TimeSpan]::FromSeconds([Math]::Min($limit, $Remaining))
    $cancel = [Threading.CancellationTokenSource]::new($timeout)
    $request = [Net.Http.HttpRequestMessage]::new($method, $Uri)
    $response = $null
    try {
        if ($Upload) {
            $request.Content = [Net.Http.MultipartFormDataContent]::new()
            $content = [Net.Http.StreamContent]::new($Upload.OpenRead())
            $request.Content.Add($content, 'file', $Upload.Name)
            $content.Headers.ContentType = [Net.Http.Headers.MediaTypeHeaderValue]::new('application/octet-stream')
        }
        try {
            $response = $Client.SendAsync($request, [Net.Http.HttpCompletionOption]::ResponseContentRead, $cancel.Token).GetAwaiter().GetResult()
        } catch [Net.Http.HttpRequestException], [OperationCanceledException], [IO.IOException] {
            return @{ Status = 0; RetryAfter = 0.0 }
        }
        $result = @{ Status = [int]$response.StatusCode; RetryAfter = Get-P4kxRetryDelay $response.Headers.RetryAfter }
        if ($response.IsSuccessStatusCode) {
            $text = $response.Content.ReadAsStringAsync().GetAwaiter().GetResult()
            $envelope = ConvertFrom-P4kxEvidenceJson $text -AsHashtable -PreserveDates
            if (!(Test-P4kxEvidenceObject $envelope)) { throw 'Invalid scan response envelope.' }
            $result.Data = $envelope.data
        }
        return $result
    } finally {
        if ($response) { $response.Dispose() }
        $request.Dispose()
        $cancel.Dispose()
    }
}
