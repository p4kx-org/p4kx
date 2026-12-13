$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'evidence-scalars.ps1')
. (Join-Path $PSScriptRoot 'platform-contract.ps1')

function Assert-P4kxSbomComponent {
    param($Sbom, [string]$Binary, [string]$Version)

    if (!(Test-P4kxEvidenceObject $Sbom) -or ![object]::Equals($Sbom.bomFormat, 'CycloneDX') -or
        !(Test-P4kxEvidenceObject $Sbom.metadata) -or !(Test-P4kxEvidenceObject $Sbom.metadata.component) -or
        ![object]::Equals($Sbom.metadata.component.name, $Binary) -or
        ![object]::Equals($Sbom.metadata.component.version, $Version) -or
        $Sbom.components -isnot [array] -or !$Sbom.components.Count) {
        throw "SBOM '$Binary' lacks native component metadata."
    }
    foreach ($component in $Sbom.components) {
        if (!(Test-P4kxEvidenceObject $component)) { throw "Invalid dependency object in the SBOM for '$Binary'." }
    }
}

function Assert-P4kxTargetSbom {
    param($Sbom, [string]$Binary, [string]$Target, [string]$Version, [string]$Role)

    Assert-P4kxSbomComponent $Sbom $Binary $Version
    if ($Sbom.metadata.properties -isnot [array]) { throw "Missing SBOM properties for '$Binary'." }
    foreach ($property in $Sbom.metadata.properties) {
        if (!(Test-P4kxEvidenceObject $property) -or $property.name -isnot [string]) {
            throw "SBOM '$Binary' has an invalid metadata property."
        }
    }
    $identity = @{ 'p4kx:target'=$Target; 'p4kx:binary'=$Binary; 'p4kx:role'=$Role }
    foreach ($key in $identity.Keys) {
        $matchesForKey = @($Sbom.metadata.properties | Where-Object { [object]::Equals($_.name, $key) })
        if ($matchesForKey.Count -ne 1 -or ![object]::Equals($matchesForKey[0].value, $identity[$key])) {
            throw "SBOM '$Binary' has a missing, incorrect or repeated identity property '$key'."
        }
    }
}

<#
.SYNOPSIS
Checks each application SBOM before signing and during release assembly.
#>
function Assert-P4kxReleaseSboms {
    param([string]$AssetDirectory, [string]$Target, [string]$Version)

    $prefix = Get-P4kxAssetPrefix (Get-P4kxPlatform $Target) $Version
    $maxPredicateBytes = 16MB
    foreach ($binary in 'p4kx', 'p4kx-gui', 'p4kx-mcp') {
        $name = "$prefix-$binary.cdx.json"
        $file = Get-Item -LiteralPath (Join-Path $AssetDirectory $name)
        if ($file.Length -gt $maxPredicateBytes) { throw "SBOM '$name' exceeds the attestation size limit." }
        $sbom = ConvertFrom-P4kxEvidenceJson (Get-Content -LiteralPath $file.FullName -Raw) -PreserveDates
        Assert-P4kxTargetSbom $sbom $binary $Target $Version 'application'
        foreach ($field in 'bomFormat', 'specVersion', 'version') {
            if (![object]::Equals($sbom.PSObject.Properties[$field].Name, $field)) {
                throw "SBOM '$name' requires the exact field '$field'."
            }
        }
        if (![object]::Equals($sbom.specVersion, '1.5') -or
            !(Test-P4kxEvidenceInteger $sbom.version) -or $sbom.version -lt 1) {
            throw "SBOM '$name' requires CycloneDX 1.5 and a positive document version."
        }
        # Reproducible CycloneDX documents can omit the serial number.
        $serial = $sbom.PSObject.Properties['serialNumber']
        if ($serial -and (![object]::Equals($serial.Name, 'serialNumber') -or $serial.Value -isnot [string] -or
            $serial.Value -cnotmatch '\Aurn:uuid:[0-9a-f]{8}-(?:[0-9a-f]{4}-){3}[0-9a-f]{12}\z')) {
            throw "SBOM '$name' has an invalid serial number."
        }
    }
}

<#
.SYNOPSIS
Reads one generated binary SBOM and binds it to its actual target and distribution role.
#>
function Get-P4kxTargetSbomDocument {
    param([string]$ManifestDirectory, [string]$Binary, [string]$Target, [string]$Version, [string]$Role = 'application')
    $files = @(Get-ChildItem -LiteralPath $ManifestDirectory -Recurse -File -Filter "$($Binary)_bin.cdx.json")
    if ($files.Count -ne 1) { throw "Expected one generated SBOM for $Binary, got $($files.Count)." }
    $sbom = Get-Content -LiteralPath $files[0].FullName -Raw | ConvertFrom-Json -NoEnumerate
    Assert-P4kxSbomComponent $sbom $Binary $Version
    $properties = @($sbom.metadata.properties | Where-Object { $_ -and $_.name -cnotin @('p4kx:target','p4kx:binary','p4kx:role') })
    $properties += @(@{name='p4kx:target'; value=$Target}, @{name='p4kx:binary'; value=$Binary}, @{name='p4kx:role';value=$Role})
    $sbom.metadata | Add-Member -NotePropertyName properties -NotePropertyValue $properties -Force
    return $sbom
}

function Add-P4kxRuntimeSbomComponents {
    param($Sbom, $Runtime, $Platform)
    if ($null -ne $Runtime -and $Runtime.target -cne $Platform.target) { throw 'Runtime SBOM inventory target mismatch.' }
    foreach ($dll in $Runtime.redistributables) {
        if ($dll.sha256 -cnotmatch '^[0-9a-f]{64}$' -or $dll.machine -ne $Platform.pe_machine) { throw 'Runtime SBOM file has wrong CPU/digest.' }
        $Sbom.components += [pscustomobject]@{
            type='file'; name=$dll.name; 'bom-ref'="microsoft-runtime:$($Platform.target)/$($dll.name)"
            hashes=@(@{alg='SHA-256'; content=$dll.sha256})
            licenses=@(@{license=@{name='Microsoft Visual Studio redistribution terms';url='https://visualstudio.microsoft.com/license-terms/'}})
            properties=@(@{name='p4kx:runtime-source';value=$dll.source})
        }
    }
}
