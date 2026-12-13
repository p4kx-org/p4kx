$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'evidence-scalars.ps1')

function Get-P4kxFlatpakApi4Version {
    <#
    .SYNOPSIS
    Requires a typed unsigned-compatible API4 observation without string or boolean coercion.
    #>
    param($Value)
    if (!(Test-P4kxEvidenceInteger $Value) -or $Value -ne 4) {
        throw 'API4 negative proof requires the measured integer interface version 4.'
    }
    return [uint32]$Value
}

function Assert-P4kxFlatpakApi4Evidence {
    <#
    .SYNOPSIS
    Binds version-specific app refusals to the recorded stock-session capability owner.
    #>
    param($Negative, $StockSession)
    if (!(Test-P4kxEvidenceObject $Negative) -or !(Test-P4kxEvidenceObject $Negative.interface) -or
        !(Test-P4kxEvidenceObject $StockSession)) { throw 'API4 evidence requires a stock session and its measured interface.' }
    $version = Get-P4kxFlatpakApi4Version $Negative.interface.interface_version
    $proof = $Negative.prerequisite
    if (!(Test-P4kxEvidenceObject $proof) -or !(Test-P4kxEvidenceInteger $proof.schema) -or $proof.schema -ne 1 -or
        ![object]::Equals($proof.outcome, 'expected-refusal') -or ![object]::Equals($proof.runtime_pass, $false) -or
        $Negative.session -isnot [string] -or [string]::IsNullOrWhiteSpace($Negative.session) -or
        ![object]::Equals($Negative.session, $StockSession.session) -or ![object]::Equals($StockSession.initial_session, $StockSession.session)) {
        throw 'API4 negative proof is unversioned, incomplete or bound to a different session.'
    }
    $owner = $Negative.interface.owner
    if ($owner -isnot [string] -or $owner -cnotmatch '\A:[0-9]+\.[0-9]+\z') {
        throw 'API4 capability owner was not observed.'
    }
    foreach ($services in @($StockSession.initial_services, $StockSession.final_services)) {
        if ($services -isnot [array]) { throw 'API4 service inventory must be an array.' }
        foreach ($service in $services) {
            if (!(Test-P4kxEvidenceObject $service) -or $service.service -isnot [string]) { throw 'Invalid API4 service identity.' }
        }
        $documents = @($services | Where-Object { [object]::Equals($_.service, 'org.freedesktop.portal.Documents') })
        if ($documents.Count -ne 1 -or ![object]::Equals($documents[0].owner, $owner)) {
            throw 'API4 capability owner differs from the retained stock-session service identities.'
        }
    }
    if (!(Test-P4kxEvidenceNames $proof.applications 'application' @('p4kx', 'p4kx-gui', 'p4kx-mcp'))) {
        throw 'API4 negative does not cover all three real apps.'
    }
    foreach ($application in $proof.applications) {
        $observed = Get-P4kxFlatpakApi4Version $application.interface_version
        if (!(Test-P4kxEvidenceInteger $application.exit_code) -or $application.exit_code -ne 1 -or $observed -ne $version -or
            ![object]::Equals($application.refusal_reason, 'unsupported-interface') -or
            ![object]::Equals($application.prerequisite, 'expected-refusal') -or ![object]::Equals($application.help, 'success') -or
            ![object]::Equals($application.version, 'success')) {
            throw 'API4 app evidence lacks a matching unsupported-interface refusal, help or version result.'
        }
    }
}
