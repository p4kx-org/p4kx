param(
    [Parameter(Mandatory)][string]$Repository,
    [Parameter(Mandatory)][scriptblock]$ReadStep
)
$ErrorActionPreference = 'Stop'

function Assert-DeferredWorkflow([bool]$Condition, [string]$Message) {
    if (-not $Condition) { throw $Message }
}

$release = Get-Content -Raw -LiteralPath (Join-Path $Repository '.github/workflows/release.yml')
$producer = Get-Content -Raw -LiteralPath (Join-Path $Repository '.github/workflows/release-windows.yml')
$consumer = Get-Content -Raw -LiteralPath (Join-Path $Repository '.github/workflows/release-windows-execute.yml')
foreach ($workflow in @($release, $producer, $consumer)) {
    $input = [regex]::Match($workflow, '(?ms)^      windows-msi-deferred-finish:\r?\n(?<body>.*?)(?=^      [a-z]|\r?\n\S|\z)').Groups['body'].Value
    Assert-DeferredWorkflow ($input -cmatch '(?m)^        type: boolean\r?$' -and
        $input -cmatch '(?m)^        default: false\r?$' -and
        $input -cmatch '(?m)^        required: false\r?$') 'Deferred Finish must default off at every workflow boundary.'
}
Assert-DeferredWorkflow ($release.Contains('windows-msi-deferred-finish: ${{ github.event_name == ''workflow_dispatch'' && github.ref_type == ''branch'' && inputs.windows-only && inputs.windows-msi-deferred-finish }}') -and
    $producer.Contains('windows-msi-deferred-finish: ${{ inputs.windows-msi-deferred-finish }}')) 'Only an explicit Windows-only branch dispatch can forward the diagnostic request.'
$publish = [regex]::Match($release, '(?ms)^  publish:\r?\n.*\z').Value
Assert-DeferredWorkflow ($publish -cmatch '(?m)^    if: github\.event_name == ''push'' && github\.ref_type == ''tag'' && !inputs\.windows-msi-deferred-finish\r?$') 'Only tag pushes with deferred MSI Finish disabled may publish.'
$admission = & $ReadStep $release 'Validate manual package scope'
$preflight = & $ReadStep $consumer 'Prepare installer inputs and the independent step allowance'
$delay = & $ReadStep $consumer 'Defer the outer MSI Finish wait for manual diagnosis'
Assert-DeferredWorkflow ($admission.Contains('DEFER_MSI_FINISH: ${{ inputs.windows-msi-deferred-finish }}') -and
    $preflight.Contains('DEFER_MSI_FINISH: ${{ inputs.windows-msi-deferred-finish }}') -and
    $preflight.Contains('DEFER_MSI_DISPATCH: ${{ github.event.inputs.windows-msi-deferred-finish }}') -and
    $preflight.Contains('WINDOWS_ONLY: ${{ github.event.inputs.windows-only }}') -and
    $preflight.Contains('LINUX_ONLY: ${{ github.event.inputs.linux-only }}') -and
    $preflight.Contains('OBSERVATION_ONLY: ${{ github.event.inputs.windows-observation-control-only }}')) 'Leaf admission must authenticate the original dispatch inputs.'
foreach ($condition in @(
    "github.event_name == 'workflow_dispatch'", "github.ref_type == 'branch'",
    'inputs.windows-msi-deferred-finish', "github.event.inputs.windows-only == 'true'",
    "github.event.inputs.windows-msi-deferred-finish == 'true'", "steps.msi-launch.outcome == 'success'",
    "env.P4KX_MSI_OBSERVER_FINISHED != 'true'", 'always() && !cancelled()'
)) {
    Assert-DeferredWorkflow ($delay.Contains($condition)) 'Deferred Finish must remain an opt-in observation of the original unfinished lifecycle.'
}
Assert-DeferredWorkflow ($delay -cmatch '(?m)^        timeout-minutes: 2\r?$' -and
    $delay -cmatch '(?m)^        continue-on-error: true\r?$' -and
    $delay.Contains('invoke-msi-observer.ps1 -Stage Delay -Directory $observer -Sequence 2 -WaitMilliseconds 75000') -and
    $delay.Contains('[void](Read-P4kxMsiCheckpoint2Delay $observer)') -and
    $delay -cnotmatch 'StartFinish|CollectFinish|Stage Start\b|Start-Process|check-msi\.ps1|GITHUB_ENV|DIAGNOSTIC_DEADLINE_UTC\s*=') 'Deferred Finish must reuse the bound delay without relaunching, collecting or extending native work.'

function Read-DeferredAdmission([string]$Step, [switch]$FirstStatement) {
    $body = [regex]::Match($Step, '(?ms)^        run: \|\r?\n(?<body>.*)\z').Groups['body'].Value
    $tokens = $null; $errors = $null
    $ast = [Management.Automation.Language.Parser]::ParseInput($body, [ref]$tokens, [ref]$errors)
    Assert-DeferredWorkflow ($errors.Count -eq 0 -and $ast.EndBlock.Statements.Count -gt 0) 'Dispatch admission must parse as PowerShell.'
    if ($FirstStatement) {
        $guard = $ast.EndBlock.Statements[0]
        Assert-DeferredWorkflow ($guard -is [Management.Automation.Language.IfStatementAst] -and
            $guard.Extent.Text.Contains('$env:DEFER_MSI_FINISH')) 'Leaf dispatch refusal must precede native preparation.'
        $body = $guard.Extent.Text
    }
    [scriptblock]::Create($body)
}

$guards = @((Read-DeferredAdmission $admission), (Read-DeferredAdmission $preflight -FirstStatement))
$names = @('GITHUB_EVENT_NAME','GITHUB_REF_TYPE','WINDOWS_ONLY','DEFER_MSI_FINISH','DEFER_MSI_DISPATCH','LINUX_ONLY','OBSERVATION_ONLY')
$cases = @(
    @('workflow_dispatch','branch','true','true','true','false','false',$false,$false),
    @('pull_request','branch','true','true','true','false','false',$true,$true),
    @('push','tag','true','true','true','false','false',$true,$true),
    @('workflow_dispatch','tag','true','true','true','false','false',$true,$true),
    @('workflow_dispatch','branch','false','true','true','false','false',$true,$true),
    @('workflow_dispatch','branch','true','true','false','false','false',$false,$true),
    @('workflow_dispatch','branch','true','true','true','true','false',$true,$true),
    @('workflow_dispatch','branch','true','true','true','false','true',$true,$true),
    @('pull_request','branch','false','false','false','false','false',$false,$false),
    @('push','tag','false','false','false','false','false',$false,$false),
    @('workflow_dispatch','branch','false','false','false','false','false',$false,$false)
)
$previous = @{}
try {
    foreach ($name in $names) { $previous[$name] = [Environment]::GetEnvironmentVariable($name) }
    foreach ($case in $cases) {
        for ($index = 0; $index -lt $names.Count; $index++) {
            [Environment]::SetEnvironmentVariable($names[$index], $case[$index])
        }
        for ($index = 0; $index -lt $guards.Count; $index++) {
            $rejected = $false
            try { & $guards[$index] } catch {
                Assert-DeferredWorkflow ($_.Exception.Message -cmatch '^(Deferred MSI Finish requires|Choose at most one native package scope)') 'Admission failed for an unexpected reason.'
                $rejected = $true
            }
            Assert-DeferredWorkflow ($rejected -eq $case[$names.Count + $index]) 'Dispatch admission accepted a foreign request or rejected the default workflow.'
        }
    }
} finally {
    foreach ($name in $names) { [Environment]::SetEnvironmentVariable($name, $previous[$name]) }
}
'PASS: default-off deferred outer Finish authenticates branch dispatch and original Windows-only inputs at both workflow boundaries.'
