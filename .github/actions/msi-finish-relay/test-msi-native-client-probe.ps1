$ErrorActionPreference = 'Stop'
[Console]::WriteLine('started')
. (Join-Path $PSScriptRoot 'msi-native-client-probe.ps1')

$self = [Diagnostics.Process]::GetCurrentProcess()
try {
    $original = [DateTimeOffset]::new($self.StartTime).ToUnixTimeMilliseconds()
    $image = [IO.Path]::GetFileName([Environment]::ProcessPath)
    $matched = Get-P4kxMsiNativeClientSample $self.Id $original $image
    if ($matched.state -cne 'running' -or $matched.cpu_ms -isnot [long] -or $matched.cpu_ms -lt 0) {
        throw 'A matching live client must report its processor time.'
    }
    $wrongStart = Get-P4kxMsiNativeClientSample $self.Id ($original-1) $image
    $wrongImage = Get-P4kxMsiNativeClientSample $self.Id $original
    foreach ($receipt in @($wrongStart, $wrongImage)) {
        if ($receipt.state -cne 'identity-mismatch' -or $null -ne $receipt.cpu_ms) {
            throw 'A mismatched process must not expose processor time.'
        }
    }
    $missing = Get-P4kxMsiNativeClientSample ([int]::MaxValue) $original
    if ($missing.state -cne 'missing' -or $null -ne $missing.cpu_ms) {
        throw 'An absent process must not expose processor time.'
    }
} finally { $self.Dispose() }
[Console]::WriteLine('live-identity-verified')

$fixture = Start-Process -FilePath ([Environment]::ProcessPath) -ArgumentList @(
    '-NoLogo', '-NoProfile', '-NonInteractive', '-Command', 'Start-Sleep -Seconds 15'
) -WindowStyle Hidden -PassThru
try {
    [Console]::WriteLine('fixture-created')
    $null = $fixture.SafeHandle
    $started = [DateTimeOffset]::new($fixture.StartTime).ToUnixTimeMilliseconds()
    $fixture.Kill($false)
    if (!$fixture.WaitForExit(3000)) { throw 'The owned synthetic process did not stop.' }
    [Console]::WriteLine('fixture-stopped')
    $exited = Get-P4kxMsiNativeClientSample $fixture.Id $started ([IO.Path]::GetFileName([Environment]::ProcessPath))
    if ($exited.state -cne 'exited' -or $exited.cpu_ms -isnot [long] -or $exited.cpu_ms -lt 0) {
        throw "A matching exited client must retain its processor time, found $($exited.state)."
    }
} finally {
    if (!$fixture.HasExited) { $fixture.Kill($false) }
    $fixture.Dispose()
}
[Console]::WriteLine('exited-identity-verified')
