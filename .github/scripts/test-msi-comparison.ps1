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

function Test-OrderDispatch([string]$Workflow) {
    $inputBlock = [regex]::Match($Workflow, '(?ms)^      windows-msi-prelude-last:\r?\n(?<body>.*?)(?=^      [a-z])').Groups['body'].Value
    Assert-Comparison ($inputBlock.Contains('type: boolean') -and $inputBlock.Contains('default: false') -and
        $inputBlock.Contains('required: false')) 'Reordering must default off for manual dispatches.'
    $script = [regex]::Match($Workflow, '(?ms)^      - name: Validate manual package scope\r?\n.*?^        run: \|\r?\n(?<body>.*?)(?=^      - )').Groups['body'].Value
    Assert-Comparison ($script.Contains('$env:PRELUDE_LAST')) 'The manual package guard must validate reordering.'
    $guard = [scriptblock]::Create($script)
    $valid = @{
        GITHUB_EVENT_NAME='workflow_dispatch'; GITHUB_REF_TYPE='branch'; WINDOWS_ONLY='true'
        MSI_COMPARISON='true'; MSI_SOURCE_RUN='456'; PRELUDE_LAST='true'
        LINUX_ONLY='false'; DEFER_MSI_FINISH='false'; OBSERVATION_ONLY='false'
    }
    $invalid = @{
        GITHUB_EVENT_NAME='pull_request'; GITHUB_REF_TYPE='tag'; WINDOWS_ONLY='false'
        MSI_COMPARISON='false'; MSI_SOURCE_RUN=''; LINUX_ONLY='true'; DEFER_MSI_FINISH='true'; OBSERVATION_ONLY='true'
    }
    $saved = @{}
    try {
        foreach ($name in $valid.Keys) {
            $saved[$name] = [Environment]::GetEnvironmentVariable($name)
            [Environment]::SetEnvironmentVariable($name, $valid[$name])
        }
        & $guard
        foreach ($name in $invalid.Keys) {
            [Environment]::SetEnvironmentVariable($name, $invalid[$name])
            Assert-ComparisonRefused $guard "Reordering with invalid $name was accepted."
            [Environment]::SetEnvironmentVariable($name, $valid[$name])
        }
        $env:MSI_SOURCE_RUN = 'invalid'
        Assert-ComparisonRefused $guard 'A non-numeric baseline was accepted.'
        $env:PRELUDE_LAST = 'false'
        $env:MSI_SOURCE_RUN = ''
        & $guard
        $env:MSI_COMPARISON = 'false'
        & $guard
    } finally {
        foreach ($name in $saved.Keys) { [Environment]::SetEnvironmentVariable($name, $saved[$name]) }
    }
}

function Test-OrderBaseline([string]$Target, [string]$Digest, [string]$ProducerRun) {
    $other = 'aarch64-pc-windows-msvc'
    $manifests = @{$Target=$Digest; $other=('b'*64)}
    $admissions = foreach ($cpu in $Target,$other) {
        @{target=$cpu; run='456'; attempt='1'; producer_run=$ProducerRun; revision=$env:GITHUB_SHA
          leg='synchronous'; prelude_last=$false; manifests=$manifests}
    }
    $records = $admissions | ConvertTo-Json -Depth 4 | ConvertFrom-Json -AsHashtable
    $identity = @{Run='456'; Attempt='1'; ProducerRun=$ProducerRun}
    foreach ($cpu in $Target,$other) {
        Assert-P4kxMsiOrderBaseline @identity -Records $records -Target $cpu -Digest $manifests[$cpu]
    }
    $identity.Target = $Target
    $identity.Digest = $Digest
    Assert-ComparisonRefused { Assert-P4kxMsiOrderBaseline @identity -Records @($records[0]) } 'Missing admission was accepted.'
    $invalid = @(
        @{run='123'; attempt='2'; producer_run='789'; revision=('c'*40); leg='observed'; target=$Target; prelude_last=$true}
        @{run=$true; attempt=1; revision=@($env:GITHUB_SHA); leg=$true; prelude_last='false'}
        @{manifests=@{$Target=('f'*64); $other=$manifests[$other]}}
        @{manifests=@{$Target=$true; $other=$manifests[$other]}}
        @{manifests=@{$Target=$Digest; unknown=$manifests[$other]}}
    )
    foreach ($case in $invalid) {
        foreach ($key in $case.Keys) {
            $bad = @{} + $records[1]
            $bad[$key] = $case[$key]
            Assert-ComparisonRefused { Assert-P4kxMsiOrderBaseline @identity -Records @($records[0],$bad) } "Invalid baseline $key was accepted."
        }
    }
    $records[1].Remove('prelude_last')
    Assert-ComparisonRefused { Assert-P4kxMsiOrderBaseline @identity -Records $records } 'Unknown baseline order was accepted.'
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
. (Join-Path $PSScriptRoot 'windows-package-input-fixtures.ps1')
$values = New-P4kxSyntheticWindowsInputs $bundle $target $version
$saved = @($env:GITHUB_SHA,$env:GITHUB_RUN_ID,$env:GITHUB_RUN_ATTEMPT)
try {
    $env:GITHUB_SHA=$revision; $env:GITHUB_RUN_ID='456'; $env:GITHUB_RUN_ATTEMPT='1'
    Write-P4kxMsiComparisonInventory $bundle $target $sourceRun $version
    $digest = Confirm-P4kxMsiComparisonInventory $bundle $target $sourceRun $version
    Assert-Comparison ($digest -cmatch '^[0-9a-f]{64}\z') 'Identical complete inputs require a SHA-256 manifest.'
    Test-OrderBaseline $target $digest $sourceRun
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
Assert-Comparison ($windows.Contains('New-P4kxWindowsPackageBundle') -and $windows.Contains('MSI_PATH_GUARD_FIXTURE_SOURCE_REVISION: ${{ github.sha }}') -and
    $windows.Contains('path: ${{ env.P4KX_PACKAGE_TASK }}/native-inputs/') -and $compare.Contains('Confirm-P4kxWindowsInputInventory -Directory $bundle') -and
    !$compare.Contains('cargo build') -and !$compare.Contains('gh release download')) 'Comparisons require the exact native producer bytes.'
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
Assert-Comparison (($execute + $compare) -cnotmatch '(?m)^\s*name:\s*release-' -and
    !$execute.Contains('contents: write') -and !$compare.Contains('contents: write')) 'Comparison must not publish package payloads.'
$report = ($compare -split '(?m)^  compare-admissions:\r?$')[-1]
Assert-Comparison ($report.Contains('actions: read') -and
    $report.Contains('Write-P4kxWindowsMsiSummary -ComparisonSourceRun') -and
    $report.Contains("steps.admissions.outcome == 'success' && steps.admissions.outputs.download-path") -and
    $report -cmatch 'if: always\(\) && !cancelled\(\)\s+continue-on-error: true\s+timeout-minutes: 2\s') 'The bounded comparison report must survive failed callers and trust only digest-checked admissions.'
Test-OrderDispatch $release
Assert-Comparison ($compare.Contains('Assert-P4kxMsiOrderBaseline -Records $records') -and
    $compare.Contains('requires sealed baseline packages')) 'Reordering requires a sealed comparison and matching admissions.'
Assert-Comparison ($execute.Contains("MSI_PRELUDE_LAST: `${{ inputs.comparison-leg == 'synchronous' && github.event.inputs.windows-msi-prelude-last == 'true' }}") -and
    $execute.Contains('prelude_last=($env:MSI_PRELUDE_LAST -eq ''true'')')) 'Only an explicit synchronous replay may report reordered checks.'
$steps = [regex]::Split($execute, '(?m)(?=^      - )')
$worker = $execute.IndexOf($sync, [StringComparison]::Ordinal)
foreach ($anchor in 'portable','process','mocks') {
    $early = @($steps | Where-Object { $_.Contains("run: &$anchor |") })
    $late = @($steps | Where-Object { $_.Contains("run: *$anchor") })
    Assert-Comparison ($early.Count -eq 1 -and $late.Count -eq 1 -and
        $early[0].Contains("if: env.MSI_PRELUDE_LAST != 'true'") -and
        $late[0].Contains("if: env.MSI_PRELUDE_LAST == 'true' && steps.msi-synchronous.outcome == 'success'") -and
        $execute.IndexOf($early[0], [StringComparison]::Ordinal) -lt $worker -and
        $execute.IndexOf($late[0], [StringComparison]::Ordinal) -gt $worker -and
        [regex]::Match($early[0], 'timeout-minutes: \d+').Value -ceq [regex]::Match($late[0], 'timeout-minutes: \d+').Value -and
        !$late[0].Contains('continue-on-error')) "The bounded $anchor check must run once in the selected order."
}
