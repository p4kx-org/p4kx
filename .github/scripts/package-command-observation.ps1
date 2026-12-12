# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

function Get-P4kxPackageCommandObserver {
    if ($null -eq $MsiPhaseContext) { return @{} }
    return @{
        OnLaunched = { Write-P4kxPackageProcessLaunch $detailPhase }
        OnWaitPhase = ${function:Move-P4kxPackageCommandPhase}
    }
}

function Move-P4kxPackageCommandPhase([string]$Name, [Diagnostics.Process]$Child, [Exception]$Failure) {
    if ($null -eq $MsiPhaseContext) { return }
    $previous = $detailPhase.observation
    if ($null -ne $previous) {
        if ($previous.native_client -and $null -eq $Failure) { $previous.native_client.exit_code = $Child.ExitCode }
        Stop-P4kxMsiPhase $MsiPhaseContext $previous -Failure $Failure -RequiredCleanup:($null -ne $Failure)
        $detailPhase.observation = $null
    }
    if ($Name) {
        $client = if ($Name -ceq 'process-wait') {
            @{pid=$Child.Id; started_utc_ms=[DateTimeOffset]::new($Child.StartTime).ToUnixTimeMilliseconds(); exit_code=$null}
        }
        $detailPhase.observation = Start-P4kxMsiPhase $MsiPhaseContext "$($detailPhase.token.phase)/$Name" -NativeClient $client
    }
}

function Assert-P4kxPackageConvertedXml([string]$Path) {
    Move-P4kxPackageCommandPhase 'xml-validate'
    try {
        $xml = [xml](Get-Content -LiteralPath $Path -Raw)
        if ($xml.NativeSmoke.value -cne 'synthetic') { throw 'CLI CryXml conversion differs.' }
    } catch {
        Move-P4kxPackageCommandPhase -Failure $_.Exception
        throw
    }
    Move-P4kxPackageCommandPhase
}
