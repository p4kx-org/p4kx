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

function Get-P4kxScanErrorCode([Net.Http.HttpContent]$Content) {
    $maxDiagnosticBytes = 16KB
    if ($Content.Headers.ContentLength -gt $maxDiagnosticBytes) { return }
    try { $document = [Text.Json.JsonDocument]::Parse($Content.ReadAsStream()) }
    catch [Text.Json.JsonException] { return }
    try {
        $errorObject = $code = [Text.Json.JsonElement]::new()
        if ($document.RootElement.ValueKind -ne 'Object' -or
            !$document.RootElement.TryGetProperty('error', [ref]$errorObject) -or $errorObject.ValueKind -ne 'Object' -or
            !$errorObject.TryGetProperty('code', [ref]$code) -or $code.ValueKind -ne 'String') { return }
        $known = [string[]]@(
            'BadRequestError', 'InvalidArgumentError', 'NotAvailableYet', 'AuthenticationRequiredError',
            'UserNotActiveError', 'WrongCredentialsError', 'ForbiddenError', 'NotFoundError', 'AlreadyExistsError',
            'FailedDependencyError', 'QuotaExceededError', 'TooManyRequestsError', 'TransientError', 'DeadlineExceededError'
        )
        $index = [Array]::IndexOf($known, $code.GetString())
        if ($index -ge 0) { return $known[$index] }
    } finally { $document.Dispose() }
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
        $request.Headers.Accept.ParseAdd('application/json')
        if ($Upload) {
            $boundary = [Guid]::NewGuid().ToString('N')
            $request.Content = [Net.Http.MultipartFormDataContent]::new($boundary)
            $request.Content.Headers.ContentType = [Net.Http.Headers.MediaTypeHeaderValue]::Parse("multipart/form-data; boundary=$boundary")
            $content = [Net.Http.StreamContent]::new($Upload.OpenRead())
            # RFC 7578 section 4.2 forbids the filename* parameter emitted by the filename overload.
            $request.Content.Add($content)
            $content.Headers.ContentDisposition.Name = '"file"'
            $content.Headers.ContentDisposition.FileName = '"{0}"' -f $Upload.Name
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
        } else {
            $result.ErrorCode = Get-P4kxScanErrorCode $response.Content
        }
        return $result
    } finally {
        if ($response) { $response.Dispose() }
        $request.Dispose()
        $cancel.Dispose()
    }
}
