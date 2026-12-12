[CmdletBinding(DefaultParameterSetName = 'Assembly')]
param(
    [Parameter(Mandatory)][string]$InputDirectory,
    [Parameter(Mandatory)][string]$AssetDirectory,
    [Parameter(Mandatory)][string]$Version,
    [Parameter(ParameterSetName = 'Scan', Mandatory)][switch]$NativeOnly,
    [Parameter(ParameterSetName = 'Assembly')][switch]$TagAttestations
)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'release-asset-inventory.ps1')

$plan = @(Get-P4kxTaggedReleaseBundlePlan $Version)
$expected = Get-P4kxReleaseInputPlan $plan -NativeOnly:$NativeOnly -TagAttestations:$TagAttestations
$files = [Collections.Generic.Dictionary[string, string]]::new([StringComparer]::Ordinal)
foreach ($inputFolder in Get-ChildItem -LiteralPath $InputDirectory -Force) {
    $name = $inputFolder.Name
    if ($inputFolder -isnot [IO.DirectoryInfo] -or ($inputFolder.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
        -not $expected.ContainsKey($name)) {
        throw "Unexpected release input '$name'."
    }
    foreach ($file in Get-P4kxExactAssetFiles $inputFolder.FullName $expected[$name]) {
        if (!$files.TryAdd($file.Name, $file.FullName)) { throw "Duplicate release file '$($file.Name)'." }
    }
    $null = $expected.Remove($name)
}
if ($expected.Count) { throw "Missing release inputs: $(($expected.Keys | Sort-Object) -join ', ')." }

# Validate every producer before combining files in a fresh directory.
$destination = New-Item -ItemType Directory -Path $AssetDirectory
foreach ($file in $files.GetEnumerator()) {
    [IO.File]::Move($file.Value, (Join-Path $destination.FullName $file.Key))
}
