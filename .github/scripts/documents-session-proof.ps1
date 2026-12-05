$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'evidence-scalars.ps1')

function Assert-P4kxDocumentsControllerEvidence {
    <#
    .SYNOPSIS
    Requires both directly held session processes to have exited on the measured bus.
    #>
    param($Controller, [string]$Session, [string]$Role)
    if (!(Test-P4kxEvidenceObject $Controller) -or !(Test-P4kxEvidenceInteger $Controller.schema) -or $Controller.schema -ne 1 -or
        ![object]::Equals($Controller.session, $Session) -or ![object]::Equals($Controller.role, $Role) -or
        ![object]::Equals($Controller.direct_processes_exited, $true) -or ![object]::Equals($Controller.signal_contract, 'direct-process-only')) {
        throw 'Owned session controller identity or direct-process teardown is incomplete.'
    }
    foreach ($process in @($Controller.bus, $Controller.worker)) {
        if (!(Test-P4kxEvidenceObject $process) -or ![object]::Equals($process.started, $true) -or ![object]::Equals($process.exited, $true) -or
            ![object]::Equals($process.signal_contract, 'direct-process-only') -or !(Test-P4kxEvidenceInteger $process.pid) -or
            $process.pid -le 0 -or !(Test-P4kxEvidenceInteger $process.exit_code)) {
            throw 'Owned session process has no complete direct-start/exit evidence.'
        }
    }
    if ($Controller.bus.pid -eq $Controller.worker.pid) { throw 'Owned bus and worker process identities are not distinct.' }
}