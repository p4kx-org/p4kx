param(
    [Parameter(Mandatory)][string]$Directory,
    [Parameter(Mandatory)][string]$Version,
    [Parameter(Mandatory)][string]$Assets
)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'release-asset-inventory.ps1')
$join = Join-Path $PSScriptRoot 'join-release-inputs.ps1'
$plan = @(Get-P4kxTaggedReleaseBundlePlan $Version)

function Add-TestArtifact([string]$Name, [string[]]$Files) {
    $folder = New-Item -ItemType Directory -Path (Join-Path $source $Name)
    foreach ($file in $Files) {
        Copy-Item -LiteralPath (Join-Path $Assets $file) -Destination $folder.FullName
    }
}

foreach ($stage in 'scan', 'rehearsal', 'tag') {
    $source = Join-Path $Directory "$stage-inputs"
    $destination = Join-Path $Directory "$stage-assets"
    $options = @{InputDirectory = $source; AssetDirectory = $destination; Version = $Version}
    if ($stage -ceq 'scan') { $options.NativeOnly = $true }
    if ($stage -ceq 'tag') { $options.TagAttestations = $true }
    foreach ($target in @((Get-P4kxPlatformContract).targets.target) + 'addon') {
        if ($stage -ceq 'scan' -and $target -ceq 'addon') { continue }
        $entries = @($plan | Where-Object producer -CEQ $target)
        $provenance = $entries | Where-Object { !$_.sbom }
        Add-TestArtifact "release-$target" $provenance.subjects
        if ($stage -ceq 'tag') { Add-TestArtifact "attestations-$target" $entries.name }
    }
    $sibling = "P4KX-$Version-x86_64-pc-windows-msvc-runtime.json"
    $original = Join-Path $source "release-x86_64-pc-windows-msvc/$sibling"
    $duplicate = Join-Path $source "release-aarch64-pc-windows-msvc/$sibling"
    Copy-Item -LiteralPath $original -Destination $duplicate
    $failure = try { & $join @options } catch { $_.Exception.Message }
    if ($failure -cne "Unexpected release asset '$sibling'." -or (Test-Path -LiteralPath $destination)) {
        throw "$stage must reject a sibling file before moving any input. Observed '$failure'."
    }
    Remove-Item -LiteralPath $duplicate

    & $join @options
    $expected = @{scan=47; rehearsal=48; tag=69}[$stage]
    $files = @(Get-ChildItem -LiteralPath $destination -Force)
    if ($files.Count -ne $expected) { throw "Wrong $stage file count." }
    foreach ($file in $files) {
        $original = Join-Path $Assets $file.Name
        if ((Get-FileHash -LiteralPath $original).Hash -cne (Get-FileHash -LiteralPath $file.FullName).Hash) {
            throw "Staging changed '$($file.Name)'."
        }
    }
}

$workflow = (Get-Content -LiteralPath (Join-Path $PSScriptRoot '../workflows/release.yml') -Raw).Replace("`r`n", "`n")
$stages = [regex]::Match($workflow, '(?ms)^  scan:.*?(?=^  publish:)').Value
if ($stages.Contains('merge-multiple: true') -or
    !$stages.Contains('artifact-ids: ${{ needs.prepare.outputs.addon-artifact-id }}' + "`n          path: release-inputs/release-addon") -or
    !$stages.Contains('artifact-ids: ${{ needs.scan.outputs.report-id }}' + "`n          path: notes/scan") -or
    !$stages.Contains('path: notes/changelog') -or
    $stages -cnotmatch '(?s)join-release-inputs\.ps1 [^\n]+ -NativeOnly.*?Get-P4kxReleaseScanAssets' -or
    $stages -cnotmatch '(?s)  assemble:.*?join-release-inputs\.ps1 [^\n]+ -TagAttestations:.*?assemble-release\.ps1') {
    throw 'Release workflows must validate isolated inputs before scanning and assembly.'
}
'PASS: scan, rehearsal and tag staging reject cross-target files and preserve all planned bytes.'
