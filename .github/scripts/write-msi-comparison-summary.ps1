param(
    [Parameter(Mandatory)][string]$Directory,
    [Parameter(Mandatory)][string]$SourceRun,
    [Parameter(Mandatory)][string]$Summary
)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'platform-contract.ps1')

$targets = @((Get-P4kxPlatformContract).targets | Where-Object os -CEQ 'windows' | Select-Object -ExpandProperty target)
$records = @{}
foreach ($file in Get-ChildItem -LiteralPath $Directory -Recurse -File -Filter 'comparison-inputs.json') {
    $record = Get-Content -LiteralPath $file.FullName -Raw | ConvertFrom-Json -AsHashtable
    if ($record.target -cnotin $targets -or $record.leg -cnotin @('observed','synchronous') -or
        $record.run -cne $env:GITHUB_RUN_ID -or $record.attempt -cne $env:GITHUB_RUN_ATTEMPT -or
        $record.revision -cne $env:GITHUB_SHA -or $record.producer_run -cne $SourceRun -or
        $record.manifests -isnot [Collections.IDictionary] -or $record.manifests.Count -ne $targets.Count) {
        throw 'Comparison admission does not match this workflow attempt.'
    }
    foreach ($target in $targets) {
        if ($record.manifests[$target] -cnotmatch '^[0-9a-f]{64}\z') { throw 'Comparison admission lacks an input manifest.' }
    }
    $key = "$($record.target)/$($record.leg)"
    if ($records.ContainsKey($key)) { throw "Duplicate comparison admission for $key." }
    $records.Add($key, $record)
}

$lines = [Collections.Generic.List[string]]::new()
$lines.Add('## Native MSI comparison')
$lines.Add('')
$lines.Add("Producer run $SourceRun. Caller job conclusions govern native execution.")
$lines.Add('')
$lines.Add('| Native caller target | Compared input manifests |')
$lines.Add('| --- | --- |')
$complete = $true
foreach ($target in $targets) {
    $original = $records["$target/observed"]
    $synchronous = $records["$target/synchronous"]
    if (!$original -or !$synchronous) {
        $complete = $false
        $missing = @('observed', 'synchronous' | Where-Object { !$records.ContainsKey("$target/$_") })
        $lines.Add("| $target | Missing admission for $($missing -join ', ') |")
        continue
    }
    foreach ($cpu in $targets) {
        if ($original.manifests[$cpu] -cne $synchronous.manifests[$cpu]) {
            $complete = $false
            $lines.Add("| $target | Input mismatch for $cpu |")
        } else {
            $lines.Add("| $target | $cpu SHA-256 $($original.manifests[$cpu]) |")
        }
    }
    if ($original.image_os -cne $synchronous.image_os -or $original.image_version -cne $synchronous.image_version) {
        $lines.Add("| $target | The two runner image versions differ. |")
    }
}
$lines | Add-Content -LiteralPath $Summary -Encoding utf8NoBOM
if (!$complete) { throw 'The input comparison lacks a complete matching pair.' }
