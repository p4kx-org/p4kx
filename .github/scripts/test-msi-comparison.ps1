param([Parameter(Mandatory)][string]$Directory)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'msi-comparison-inputs.ps1')

function Assert-Comparison([bool]$Condition, [string]$Message) {
    if (!$Condition) { throw $Message }
}

function Assert-ComparisonRefused([scriptblock]$Operation, [string]$Message) {
    try { & $Operation } catch { return }
    throw $Message
}

$sourceRun = '123'
$repo = 'p4kx-org/p4kx'
$branch = 'comparison'
$revision = 'a' * 40
$source = @{id=123; repository=@{full_name=$repo}; head_repository=@{full_name=$repo}; head_sha=$revision;
    head_branch=$branch; path='.github/workflows/release.yml'; event='workflow_dispatch'}
Assert-P4kxMsiComparisonOrigin $source $sourceRun $repo $branch $revision
foreach ($field in @('id','repository','head_repository','head_sha','head_branch','path','event')) {
    $changed = $source.Clone()
    $changed[$field] = if ($field -in 'repository','head_repository') {@{full_name='untrusted'}} else {'mismatch'}
    Assert-ComparisonRefused { Assert-P4kxMsiComparisonOrigin $changed $sourceRun $repo $branch $revision } "Invalid $field was accepted."
}

$bundle = (New-Item -ItemType Directory -Path $Directory).FullName
$target = 'x86_64-pc-windows-msvc'
$version = '0.4.2'
$values = @('validation/build.json', 'validation/next.msi', 'fixture/hello.txt', 'fixture/native-smoke.p4k',
    'msi-helper/payload/p4kx-msi-path.exe', 'comparison/p4kx-msi-registry-fixture.exe',
    'comparison/P4K-Extractor-0.2.0-x86_64.msi')
foreach ($kind in 'msi','portable-zip') { $values += 'package/' + (Get-P4kxAssetName -Target $target -Version $version -Package $kind) }
foreach ($value in $values) {
    $path = Join-Path $bundle $value
    [void][IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($path))
    [IO.File]::WriteAllText($path,$value)
}
$saved = @($env:GITHUB_SHA,$env:GITHUB_RUN_ID,$env:GITHUB_RUN_ATTEMPT)
try {
    $env:GITHUB_SHA=$revision; $env:GITHUB_RUN_ID='456'; $env:GITHUB_RUN_ATTEMPT='1'
    Write-P4kxMsiComparisonInventory $bundle $target $sourceRun $version
    $digest = Confirm-P4kxMsiComparisonInventory $bundle $target $sourceRun $version
    Assert-Comparison ($digest -cmatch '^[0-9a-f]{64}\z') 'Identical complete inputs require a SHA-256 manifest.'
    foreach ($value in $values) {
        $path = Join-Path $bundle $value
        [IO.File]::WriteAllText($path, 'different')
        Assert-ComparisonRefused { Confirm-P4kxMsiComparisonInventory $bundle $target $sourceRun $version } "Changed input was accepted: $value"
        [IO.File]::WriteAllText($path, $value)
    }
    Assert-ComparisonRefused { Confirm-P4kxMsiComparisonInventory $bundle 'aarch64-pc-windows-msvc' $sourceRun $version } 'Other CPU was accepted.'
    Assert-ComparisonRefused { Confirm-P4kxMsiComparisonInventory $bundle $target '999' $version } 'Other producer was accepted.'
    $env:GITHUB_RUN_ATTEMPT='2'
    Assert-Comparison ((Confirm-P4kxMsiComparisonInventory $bundle $target $sourceRun $version) -ceq $digest) 'A retry must verify the originally sealed input bytes.'
    Assert-ComparisonRefused { Confirm-P4kxMsiComparisonInventory $bundle $target $sourceRun $version -LatestAttempt '0' } 'Invalid upper attempt bound was accepted.'
    $required = Join-Path $bundle 'comparison/P4K-Extractor-0.2.0-x86_64.msi'
    [IO.File]::WriteAllText((Join-Path $bundle 'unrelated.txt'),'different set')
    [IO.File]::Delete($required)
    Assert-ComparisonRefused { Write-P4kxMsiComparisonInventory $bundle $target $sourceRun $version } 'Missing predecessor was sealed.'
    [IO.File]::WriteAllText($required,'comparison/P4K-Extractor-0.2.0-x86_64.msi')
    [IO.File]::Delete((Join-Path $bundle 'unrelated.txt'))
    Write-P4kxMsiComparisonInventory $bundle $target $sourceRun $version
    Assert-ComparisonRefused { Confirm-P4kxMsiComparisonInventory $bundle $target $sourceRun $version -LatestAttempt '1' } 'Future inventory attempt was accepted.'
} finally {
    $env:GITHUB_SHA=$saved[0]; $env:GITHUB_RUN_ID=$saved[1]; $env:GITHUB_RUN_ATTEMPT=$saved[2]
}

$workflows = Join-Path $PSScriptRoot '../workflows'
$release = Get-Content -Raw -LiteralPath (Join-Path $workflows 'release.yml')
$windows = Get-Content -Raw -LiteralPath (Join-Path $workflows 'release-windows.yml')
$compare = Get-Content -Raw -LiteralPath (Join-Path $workflows 'windows-msi-comparison.yml')
$execute = Get-Content -Raw -LiteralPath (Join-Path $workflows 'release-windows-execute.yml')
Assert-Comparison ($release.Contains("github.event_name == 'workflow_dispatch' && github.ref_type == 'branch' && inputs.windows-only && inputs.windows-msi-comparison")) 'Comparison must explicitly select a Windows-only branch dispatch.'
Assert-Comparison ($windows.Contains("if: inputs.windows-msi-source-run == ''") -and $windows.Contains("needs.build.result == 'success' && !inputs.windows-msi-comparison")) 'Reused inputs must skip production and comparison must use its own consumers.'
Assert-Comparison ($compare.Contains('leg: [observed, synchronous]') -and $compare.Contains('fail-fast: false') -and $compare.Contains('needs: inputs')) 'Both independent callers must follow a single immutable input stage.'
Assert-Comparison ($compare.IndexOf('Assert-P4kxMsiComparisonOrigin', [StringComparison]::Ordinal) -lt $compare.IndexOf('uses: actions/download-artifact@', [StringComparison]::Ordinal) -and $compare.Contains('digest-mismatch: error')) 'External input is admitted before digest-checked download.'
Assert-Comparison ($execute.IndexOf('Confirm-P4kxMsiComparisonInventory', [StringComparison]::Ordinal) -lt $execute.IndexOf('Execute portable CLI', [StringComparison]::Ordinal)) 'Both callers must validate inputs before executing packaged code.'
$sync = [regex]::Match($execute, '(?ms)^      - name: Execute the native MSI lifecycle synchronously\r?\n.*?(?=^      - )').Value
Assert-Comparison ($sync.Contains("if: inputs.comparison-leg == 'synchronous'") -and $sync.Contains('fromJSON(steps.msi-budget.outputs.minutes)') -and $sync.Contains('Assert-P4kxMsiStepAdmission') -and $sync.Contains('check-msi.ps1 @parameters') -and $sync -cnotmatch 'AdmissionOnly|LifecycleWorker|continue-on-error|invoke-msi-observer') 'The synchronous caller requires the complete bounded native lifecycle.'
Assert-Comparison ($sync.Contains("P4KX_MSI_SYNC_TRACE: 'true'") -and [regex]::Matches($execute, 'P4KX_MSI_SYNC_TRACE:').Count -eq 1) 'The acknowledged marker flag belongs only to the synchronous execution step.'
foreach ($name in 'Stage manual synchronous checkpoint transport','Start the source-bound synchronous checkpoint publisher') {
    $manualStep = [regex]::Match($execute, '(?ms)^      - name: '+[regex]::Escape($name)+'\r?\n.*?(?=^      - )').Value
    Assert-Comparison ($manualStep.Contains("if: inputs.comparison-leg == 'synchronous'") -and !$manualStep.Contains('continue-on-error')) 'Checkpoint transport requires the manual caller and successful setup.'
}
Assert-Comparison ($execute.Contains("steps.msi-release-record.outcome == 'success' && inputs.comparison-leg == ''") -and !$compare.Contains('contents: write')) 'Comparison must not publish package payloads.'
