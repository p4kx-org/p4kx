param([Parameter(Mandatory)][string]$Directory)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'msi-observer-finish-stamps.ps1')

$previous = @{}
$environment = @{
    GITHUB_SHA=('a' * 40); GITHUB_RUN_ID='123'; GITHUB_RUN_ATTEMPT='2';
    P4KX_TARGET='x86_64-pc-windows-msvc'
}
try {
    foreach ($key in $environment.Keys) {
        $previous[$key] = [Environment]::GetEnvironmentVariable($key)
        [Environment]::SetEnvironmentVariable($key, $environment[$key])
    }
    if (Open-P4kxMsiFinishStamps $Directory) { throw 'A stamp writer requires the original request.' }
    $stampDir = Join-Path $Directory 'finish-stamps'
    $null = [IO.Directory]::CreateDirectory($Directory)
    $request = Join-Path $Directory 'request.json'
    Write-P4kxDetachedReceipt $request @{
        schema=1; role='native-msi-observer-request'; mode='Lifecycle'; revision=$env:GITHUB_SHA;
        run=$env:GITHUB_RUN_ID; attempt=$env:GITHUB_RUN_ATTEMPT; target=$env:P4KX_TARGET
    }
    $context = Open-P4kxMsiFinishStamps $Directory
    if ($null -eq $context -or -not [IO.Directory]::Exists($stampDir)) { throw 'The verified request must create its stamp directory.' }
    Write-P4kxMsiFinishStamp $context 1 launch enter
    $first = Join-Path $stampDir '01.json'
    $before = Get-P4kxDetachedReceiptDigest $first
    Write-P4kxMsiFinishStamp $context 1 launch return -WarningAction SilentlyContinue
    if ((Get-P4kxDetachedReceiptDigest $first) -cne $before) { throw 'A phase stamp must be immutable.' }
    $initial = Read-P4kxDetachedReceipt $first
    if ($initial.schema -ne 1 -or $initial.role -cne 'native-msi-finish-stamp' -or
        $initial.sequence -ne 1 -or $initial.stage -cne 'launch' -or $initial.status -cne 'enter' -or
        $initial.request_sha256 -cne (Get-P4kxDetachedReceiptDigest $request) -or
        $initial.revision -cne $env:GITHUB_SHA -or $initial.run -cne $env:GITHUB_RUN_ID -or
        $initial.attempt -cne $env:GITHUB_RUN_ATTEMPT -or $initial.target -cne $env:P4KX_TARGET -or
        $initial.launch_sha256 -or $initial.collection_cutoff_utc) {
        throw 'The entry stamp gained foreign or unobserved launch evidence.'
    }
    $context.launch_sha256 = 'b' * 64
    $context.collection_cutoff_utc = [DateTimeOffset]::UtcNow.AddMinutes(1).ToString('o')
    Write-P4kxMsiFinishStamp $context 7 wait error
    $failure = Read-P4kxDetachedReceipt (Join-Path $stampDir '07.json')
    if ($failure.sequence -ne 7 -or $failure.stage -cne 'wait' -or $failure.status -cne 'error' -or
        $failure.launch_sha256 -cne $context.launch_sha256 -or
        $failure.collection_cutoff_utc -cne $context.collection_cutoff_utc -or
        $failure.Count -ne 13) {
        throw 'The failure stamp must carry only its bound diagnostic evidence.'
    }
    $env:GITHUB_RUN_ATTEMPT = '3'
    $forged = Open-P4kxMsiFinishStamps $Directory -WarningAction SilentlyContinue
    if ($null -ne $forged) { throw 'A foreign attempt opened the original stamp directory.' }
} finally {
    foreach ($key in $previous.Keys) { [Environment]::SetEnvironmentVariable($key, $previous[$key]) }
}
