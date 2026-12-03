# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

function Move-P4kxPackageConvertPhase([string]$Name, [Diagnostics.Process]$Child, [Exception]$Failure) {
    if ($null -eq $MsiPhaseContext) { return }
    $previous = $detailPhase.convert
    if ($null -ne $previous) {
        if ($previous.native_client -and $null -eq $Failure) { $previous.native_client.exit_code = $Child.ExitCode }
        Stop-P4kxMsiPhase $MsiPhaseContext $previous -Failure $Failure -RequiredCleanup:($null -ne $Failure)
        $detailPhase.convert = $null
    }
    if ($Name) {
        $client = if ($Name -ceq 'process-wait') {
            @{pid=$Child.Id; started_utc_ms=[DateTimeOffset]::new($Child.StartTime).ToUnixTimeMilliseconds(); exit_code=$null}
        }
        $detailPhase.convert = Start-P4kxMsiPhase $MsiPhaseContext "$($detailPhase.token.phase)/$Name" -NativeClient $client
    }
}

function Assert-P4kxPackageConvertedXml([string]$Path) {
    Move-P4kxPackageConvertPhase 'xml-validate'
    try {
        $xml = [xml](Get-Content -LiteralPath $Path -Raw)
        if ($xml.NativeSmoke.value -cne 'synthetic') { throw 'CLI CryXml conversion differs.' }
    } catch {
        Move-P4kxPackageConvertPhase -Failure $_.Exception
        throw
    }
    Move-P4kxPackageConvertPhase
}
