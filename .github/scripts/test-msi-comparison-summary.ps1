param([Parameter(Mandatory)][string]$Directory)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'platform-contract.ps1')

$root = (New-Item -ItemType Directory -Path $Directory).FullName
$output = Join-Path $root 'summary.md'
$targets = @((Get-P4kxPlatformContract).targets | Where-Object os -CEQ 'windows' | Select-Object -ExpandProperty target)
$digests = @{}
foreach ($target in $targets) { $digests[$target] = 'a' * 64 }
$reporter = Join-Path $PSScriptRoot 'write-msi-comparison-summary.ps1'

function Assert-ComparisonSummaryFailure([string]$Expected) {
    $rejected = $false
    try { & $reporter -Directory $root -SourceRun '123' -Summary $output } catch { $rejected = $true }
    if (!$rejected -or !(Get-Content -LiteralPath $output -Raw).Contains($Expected)) {
        throw "Expected a failing comparison report containing $Expected."
    }
}

foreach ($target in $targets) {
    foreach ($leg in 'observed','synchronous') {
        $case = New-Item -ItemType Directory -Path (Join-Path $root "$target-$leg")
        $record = @{target=$target;leg=$leg;revision=$env:GITHUB_SHA;run=$env:GITHUB_RUN_ID;attempt=$env:GITHUB_RUN_ATTEMPT;
            producer_run='123';image_os='synthetic';image_version='same-image';manifests=$digests}
        $record | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $case.FullName 'comparison-inputs.json')
    }
}
& $reporter -Directory $root -SourceRun '123' -Summary $output
$text = Get-Content -LiteralPath $output -Raw
if ([regex]::Matches($text, 'SHA-256 a{64}').Count -ne 4) { throw 'Expected both inventory digests for each CPU.' }

$caseFile = Join-Path $root "$($targets[0])-synchronous/comparison-inputs.json"
$record = Get-Content -LiteralPath $caseFile -Raw | ConvertFrom-Json -AsHashtable
$record.manifests[$targets[1]] = 'b' * 64
$record | ConvertTo-Json | Set-Content -LiteralPath $caseFile
Assert-ComparisonSummaryFailure 'Input mismatch'
[IO.File]::Delete($caseFile)
Assert-ComparisonSummaryFailure 'Missing admission for synchronous'
