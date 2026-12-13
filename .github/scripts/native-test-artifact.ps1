function Assert-P4kxNativeTestArtifactId([string]$Id) {
    $maxJavaScriptSafeInteger = 9007199254740991L
    if ($Id -cnotmatch '\A[1-9][0-9]{0,15}\z' -or [long]$Id -gt $maxJavaScriptSafeInteger) {
        throw 'Expected exactly one native test archive ID.'
    }
}

function Select-P4kxNativeTestArtifact([string]$First, [string]$FirstId, [string]$Retry, [string]$RetryId) {
    $id = if ($First -ceq 'success' -and $Retry -ceq 'skipped') {
        $FirstId
    } elseif ($First -ceq 'failure' -and $Retry -ceq 'success') {
        $RetryId
    } else {
        throw 'No unambiguous successful native test archive upload.'
    }
    Assert-P4kxNativeTestArtifactId $id
    return $id
}
