$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'platform-contract.ps1')

function Get-P4kxTaggedReleaseBundlePlan([string]$Version) {
    $contract = Get-P4kxPlatformContract
    foreach ($row in $contract.targets) {
        $prefix = Get-P4kxAssetPrefix $row $Version
        $packages = @(foreach ($format in $row.packages) {
            Get-P4kxAssetName -Target $row.target -Version $Version -Package $format
        })
        $sboms = @(foreach ($binary in @('p4kx', 'p4kx-gui', 'p4kx-mcp')) {
            "$prefix-$binary.cdx.json"
        })
        $metadata = @("$prefix-runtime.json")
        if ($row.os -cin @('linux', 'windows')) {
            $metadata += "$prefix-package-tools.json"
        }
        if ($row.os -ceq 'linux') {
            $metadata += "$prefix-appimage-corresponding-source.tar.gz"
            $metadata += @(foreach ($name in $packages) { "$name.producer.json" })
        }
        $workflow = '.github/workflows/release-attest.yml'
        [pscustomobject]@{
            producer = $row.target
            name = "$prefix-provenance.sigstore.json"
            workflow = $workflow
            predicate = 'https://slsa.dev/provenance/v1'
            subjects = $packages + $sboms + $metadata
            sbom = $null
        }
        foreach ($sbom in $sboms) {
            [pscustomobject]@{
                producer = $row.target
                name = "$sbom.sigstore.json"
                workflow = $workflow
                predicate = 'https://cyclonedx.org/bom'
                subjects = $packages
                sbom = $sbom
            }
        }
    }
    [pscustomobject]@{
        producer = 'addon'
        name = "P4KX-$Version-addon-provenance.sigstore.json"
        workflow = '.github/workflows/release.yml'
        predicate = 'https://slsa.dev/provenance/v1'
        subjects = @("p4kx_importer-$Version.zip")
        sbom = $null
    }
}

function Get-P4kxReleaseChecksumNames {
    'SHA256SUMS.txt', 'SHA3-512SUMS.txt'
}

function Get-P4kxReleaseInputPlan {
    param([object[]]$Plan, [switch]$TagAttestations, [switch]$NativeOnly)
    $inputs = [Collections.Generic.Dictionary[string, string[]]]::new([StringComparer]::Ordinal)
    foreach ($group in $Plan | Group-Object producer -CaseSensitive) {
        if ($NativeOnly -and $group.Name -ceq 'addon') { continue }
        $subjects = @($group.Group | Select-Object -ExpandProperty subjects | Sort-Object -Unique -CaseSensitive)
        $inputs.Add("release-$($group.Name)", $subjects)
        if ($TagAttestations) { $inputs.Add("attestations-$($group.Name)", $group.Group.name) }
    }
    $inputs
}

function Get-P4kxExactAssetFiles {
    param([string]$Directory, [string[]]$Names, [string[]]$Replaceable = @())
    $required = [Collections.Generic.HashSet[string]]::new($Names, [StringComparer]::Ordinal)
    if ($required.Count -ne $Names.Count) { throw 'Multiple release inputs claim the same file.' }
    $ignored = [Collections.Generic.HashSet[string]]::new($Replaceable, [StringComparer]::Ordinal)
    foreach ($file in Get-ChildItem -LiteralPath $Directory -Force) {
        if ($file -isnot [IO.FileInfo] -or ($file.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
            throw "Release asset '$($file.Name)' is not a regular file."
        }
        if ($ignored.Contains($file.Name)) { continue }
        if (-not $required.Remove($file.Name)) {
            throw "Unexpected release asset '$($file.Name)'."
        }
        if ($file.Length -le 0) { throw "Empty release asset '$($file.Name)'." }
        $file
    }
    if ($required.Count) {
        throw "Missing release assets: $(($required | Sort-Object) -join ', ')."
    }
}

function Get-P4kxReleaseFiles {
    param(
        [Parameter(Mandatory)][string]$Directory,
        [Parameter(Mandatory)][object[]]$Plan,
        [switch]$TagAttestations,
        [switch]$IncludeChecksums
    )
    $inputs = Get-P4kxReleaseInputPlan $Plan -TagAttestations:$TagAttestations
    $names = @(foreach ($group in $inputs.Values) { $group })
    $checksums = @(Get-P4kxReleaseChecksumNames)
    if ($IncludeChecksums) {
        Get-P4kxExactAssetFiles $Directory ($names + $checksums)
    } else {
        Get-P4kxExactAssetFiles $Directory $names -Replaceable $checksums
    }
}
