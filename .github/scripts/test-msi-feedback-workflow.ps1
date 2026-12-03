param([string]$Repository=(Split-Path (Split-Path $PSScriptRoot -Parent) -Parent))
$ErrorActionPreference='Stop'

function Assert-FeedbackWorkflow([bool]$Condition,[string]$Message) {
    if(-not $Condition){throw $Message}
}
function Get-FeedbackWorkflowStep([string]$Text,[string]$Name) {
    $pattern='(?ms)^      - name: '+[regex]::Escape($Name)+'\r?\n.*?(?=^      - |\z)'
    $matches=[regex]::Matches($Text,$pattern)
    if($matches.Count -ne 1){throw "Expected one actual workflow step: $Name"}
    return $matches[0].Value
}

$release=Get-Content -Raw -LiteralPath (Join-Path $Repository '.github/workflows/release.yml')
$control=[regex]::Match($release,'(?ms)^  windows-observation-control:\r?\n.*?(?=^  \w)').Value
Assert-FeedbackWorkflow ($control.Contains("github.event_name == 'pull_request'") -and
    $control.Contains("github.event_name == 'workflow_dispatch' && inputs.windows-observation-control-only") -and
    $control.Contains('uses: ./.github/workflows/windows-msi-detached-control.yml')) 'Native observation control must exercise release pull requests and remain selectable on its own.'

$workflow=Get-Content -Raw -LiteralPath (Join-Path $Repository '.github/workflows/release-windows-execute.yml')
$verify=[regex]::Match($workflow,'(?ms)^  verify:\r?\n.*\z').Value
Assert-FeedbackWorkflow ($verify.Length -gt 0) 'Native Windows consumer job is missing.'
Assert-FeedbackWorkflow ($verify -cmatch '(?m)^    timeout-minutes: 45\r?$') 'The native consumer job must remain bounded to 45 minutes.'
Assert-FeedbackWorkflow ($verify.Contains('UtcNow.AddMinutes(35)')) 'The original 35-minute absolute diagnostic deadline changed.'
$download = Get-FeedbackWorkflowStep $verify 'Download native Windows package inputs'
$retry = Get-FeedbackWorkflowStep $verify 'Retry native Windows package input download'
$select = Get-FeedbackWorkflowStep $verify 'Select the successful native Windows package inputs'
$validate = Get-FeedbackWorkflowStep $verify 'Validate release build source, native CPU and toolchain before execution'
$pinnedDownload = 'uses: actions/download-artifact@9000827ccba6bdab643e8b6fd33ac0654aef8333'
foreach ($step in $download,$retry) {
    Assert-FeedbackWorkflow ($step.Contains($pinnedDownload) -and $step.Contains('pattern: windows-build-*') -and
        $step.Contains('digest-mismatch: error') -and -not ($step -match '(?m)^          (run-id|repository|github-token):')) 'Both attempts must require the pinned current-run native artifacts and their digests.'
}
Assert-FeedbackWorkflow ([regex]::Matches($verify,[regex]::Escape($pinnedDownload)).Count -eq 2 -and
    $download.Contains('id: windows-input-download') -and $download.Contains('continue-on-error: true') -and
    $download -cmatch '(?m)^        timeout-minutes: 3\r?$' -and
    $download.Contains('path: ${{ env.P4KX_PACKAGE_TASK }}/windows-inputs/first') -and
    $retry.Contains('id: windows-input-retry') -and $retry.Contains("steps.windows-input-download.outcome == 'failure'") -and
    $retry -cmatch '(?m)^        timeout-minutes: 3\r?$' -and -not $retry.Contains('continue-on-error:') -and
    $retry.Contains('path: ${{ env.P4KX_PACKAGE_TASK }}/windows-inputs/retry')) 'Native inputs may retry once into a fresh directory, with ordinary failure on a failed retry.'
Assert-FeedbackWorkflow ($verify.IndexOf($download,[StringComparison]::Ordinal) -lt $verify.IndexOf($retry,[StringComparison]::Ordinal) -and
    $verify.IndexOf($retry,[StringComparison]::Ordinal) -lt $verify.IndexOf($select,[StringComparison]::Ordinal) -and
    $verify.IndexOf($select,[StringComparison]::Ordinal) -lt $verify.IndexOf($validate,[StringComparison]::Ordinal) -and
    $select.Contains("steps.windows-input-download.outcome == 'success'") -and
    $select.Contains('steps.windows-input-download.outputs.download-path || steps.windows-input-retry.outputs.download-path') -and
    -not ($select -match '(?m)^        (if|continue-on-error):') -and
    -not ($validate -match '(?m)^        (if|continue-on-error):') -and
    $validate.Contains('Join-Path $env:P4KX_WINDOWS_INPUTS') -and $validate.Contains('-ValidateArchive') -and
    -not $verify.Contains('artifacts/windows-build-')) 'Select completed download output before the original mandatory package admission.'
$runner=Get-Content -Raw -LiteralPath (Join-Path $Repository '.github/scripts/msi-diagnostic-runner.ps1')
$budgetOwner=Join-Path $Repository '.github/scripts/msi-diagnostic-budget.ps1'
if(Test-Path -LiteralPath $budgetOwner){$runner+=Get-Content -Raw -LiteralPath $budgetOwner}
Assert-FeedbackWorkflow ($runner.Contains('600000')) 'The existing ten-minute worker maximum changed.'
Assert-FeedbackWorkflow (-not $runner.Contains('-OnOutput') -and -not $runner.Contains('[Console]::Out')) 'Native MSI supervision must persist its phase evidence independently of the console sink.'
$installer=Get-FeedbackWorkflowStep $verify 'Installer metadata, upgrade, downgrade, rollback, CPU replacement and preservation'
$admission=Get-FeedbackWorkflowStep $verify 'Observe native MSI worker admission without installing'
$refresh=Get-FeedbackWorkflowStep $verify 'Refresh installer allowance against the original deadline'
Assert-FeedbackWorkflow ($verify.IndexOf($admission,[StringComparison]::Ordinal) -lt $verify.IndexOf($refresh,[StringComparison]::Ordinal)) 'Read-only admission must precede the refreshed allowance for the native lifecycle.'
Assert-FeedbackWorkflow ($refresh -cmatch '(?m)^        id: msi-budget\r?$' -and $refresh -cmatch '(?m)^        timeout-minutes: 1\r?$' -and
    $refresh.Contains('prepare-msi-feedback.ps1') -and $refresh.Contains("'installer-check/lifecycle-feedback'") -and
    -not ($refresh -match '(?m)^        (if|continue-on-error|env):')) 'Lifecycle must consume a newly prepared allowance under the original deadline.'
Assert-FeedbackWorkflow ($verify -cmatch '(?ms)^      - name: Refresh installer allowance against the original deadline\r?\n(?:(?!^      - ).)*^      - name: Installer metadata, upgrade, downgrade, rollback, CPU replacement and preservation\r?$') 'No step may intervene between the refreshed allowance and the installer.'
Assert-FeedbackWorkflow ($admission.Contains('check-msi.ps1 @parameters -AdmissionOnly') -and $admission.Contains("'msi-admission'") -and
    $admission -cmatch '(?m)^        timeout-minutes: 2\r?$' -and $admission -cmatch '(?m)^        continue-on-error: true\r?$') 'Read-only native admission requires a separately bounded step and diagnostic directory.'
Assert-FeedbackWorkflow ($installer -cmatch '(?m)^        timeout-minutes: \$\{\{ fromJSON\(steps\.msi-budget\.outputs\.minutes\) \}\}\r?$') 'Installer workflow step lacks an independent deadline-derived runner timeout.'
Assert-FeedbackWorkflow ($installer -cnotmatch '(?m)^        continue-on-error:' -and
    [regex]::Matches($installer,'(?m)^        if:').Count -eq 1 -and $installer.Contains("if: inputs.comparison-leg != 'synchronous'")) 'The observed lifecycle remains mandatory except on the separate synchronous diagnostic caller.'
$observerFinish=Get-FeedbackWorkflowStep $verify 'Finish the original native MSI lifecycle'
Assert-FeedbackWorkflow ($observerFinish -cmatch '(?m)^        shell: pwsh -NoLogo -NoProfile -NonInteractive -File "\{0\}"\r?$') 'Finish must invoke the workflow script directly with a noninteractive, profile-free PowerShell.'
$uploadPathPattern='(?m)^            ([^\r\n]+)\r?$'
$finishSequence='(?ms)^      - name: Finish the original native MSI lifecycle\r?\n(?:(?!^      - ).)*' +
    '^      - name: Retain relay status after MSI Finish failure\r?\n(?:(?!^      - ).)*' +
    '^      - name: Upload final original MSI lifecycle evidence\r?$'
Assert-FeedbackWorkflow (-not $verify.Contains('-Stage ProbeFinish') -and
    -not $verify.Contains('}}-finish-launch') -and
    $verify -cmatch $finishSequence) 'The bounded relay capture and final evidence upload must immediately follow the original Finish step.'
$detachedControl=Get-Content -Raw -LiteralPath (Join-Path $Repository '.github/workflows/windows-msi-detached-control.yml')
$harmless=Get-FeedbackWorkflowStep $detachedControl 'Check harmless ownership and deadline controls'
Assert-FeedbackWorkflow ($harmless -cmatch '(?m)^        timeout-minutes: 1\r?$' -and
    $harmless.Contains('.github/scripts/test-msi-finish-phase.ps1 -Directory ($env:P4KX_CONTROL_TASK+''-finish-phase'')')) 'The bounded native detached control must exercise the real Finish phase adapter with harmless workers.'

$prepare=Get-Content -Raw -LiteralPath (Join-Path $Repository '.github/scripts/prepare-msi-feedback.ps1')
$observerRequest=Get-Content -Raw -LiteralPath (Join-Path $Repository '.github/scripts/msi-observer-request.ps1')
Assert-FeedbackWorkflow ($prepare.Contains('"observer_finish_minutes=$($budget.observer_finish_minutes)" >> $env:GITHUB_OUTPUT') -and
    $prepare.Contains('"observer_finish_with_collection_minutes=$($budget.observer_finish_with_collection_minutes)" >> $env:GITHUB_OUTPUT') -and
    $prepare.Contains('"P4KX_MSI_STEP_MINUTES=$($budget.minutes)" >> $env:GITHUB_ENV') -and
    $observerRequest.Contains('$milliseconds = [int]$env:P4KX_MSI_STEP_MINUTES*60000') -and
    $observerRequest.Contains('observer_deadline_utc=$prepared.AddMilliseconds($milliseconds).ToString(''o'')') -and
    $observerRequest -cnotmatch 'observer_finish_(with_collection_)?minutes') 'The outer Finish allowances must preserve the original observer deadline.'
Assert-FeedbackWorkflow ($installer.Contains('id: msi-launch') -and $installer.Contains('invoke-msi-observer.ps1 -Stage Start') -and
    $observerFinish.Contains("always() && !cancelled() && steps.msi-launch.outcome == 'success'") -and
    $observerFinish.Contains('id: msi-finish') -and
    $observerFinish -cmatch '(?m)^        timeout-minutes: \$\{\{ fromJSON\(steps\.msi-budget\.outputs\.observer_finish_with_collection_minutes\) \}\}\r?$' -and
    -not $observerFinish.Contains('continue-on-error')) 'The same-step Finish retains a collection minute under the combined outer allowance after the original admitted launch.'
$installerStart=$installer.IndexOf('invoke-msi-observer.ps1 -Stage Start -Directory $observer -Invocation $invocation',[StringComparison]::Ordinal)
$prestart=$installer.IndexOf('Invoke-P4kxMsiFinishPhase -Directory $observer -Phase launch',[StringComparison]::Ordinal)
Assert-FeedbackWorkflow ($installerStart -ge 0 -and $prestart -gt $installerStart -and
    $installer.Contains("@('-Stage','StartFinish')") -and $installer.Contains('-Milliseconds 15000') -and
    $installer.IndexOf('"launch_digest=$launchDigest" >> $env:GITHUB_OUTPUT',[StringComparison]::Ordinal) -gt $prestart -and
    $installer.Contains('Could not prestart the original Finish supervisor') -and
    $observerFinish.Contains('P4KX_MSI_LAUNCH_DIGEST: ${{ steps.msi-launch.outputs.launch_digest }}') -and
    [regex]::Matches($verify,"@\('-Stage','StartFinish'\)").Count -eq 1) 'The original launcher must prestart one bounded Finish supervisor and publish its launch digest.'
$finishBody=[regex]::Match($observerFinish,'(?ms)^        run: \|\r?\n(?<body>.*)$').Groups['body'].Value
$tokens=$null;$parseErrors=$null
$null=[Management.Automation.Language.Parser]::ParseInput($finishBody,[ref]$tokens,[ref]$parseErrors)
Assert-FeedbackWorkflow ($parseErrors.Count -eq 0) 'Same-step Finish workflow does not parse as PowerShell.'
$stages=@(
    'Native MSI Finish shell::state=entered completion=unproven',
    'msi-observer-finish-phase.ps1',
    'msi-observer-finish-control.ps1',
    'Native MSI Finish outer Binding::state=enter completion=unproven',
    '$launchDigest = $env:P4KX_MSI_LAUNCH_DIGEST',
    'Get-P4kxMsiFinishContext $observer',
    'Read-P4kxMsiFinishLaunch $context -ExpectedDigest $launchDigest',
    'ConvertFrom-P4kxMsiBudgetTimestamp $launch.collection_cutoff_utc',
    'Open-P4kxMsiFinishStamps $observer',
    '"launch_digest=$launchDigest" >> $env:GITHUB_OUTPUT',
    'Native MSI Finish outer Binding::state=returned completion=unproven','Write-P4kxMsiFinishStamp $stamps 3 binding return',
    'Native MSI Finish outer Wait::state=enter completion=unproven','Write-P4kxMsiFinishStamp $stamps 6 wait enter',
    'Invoke-P4kxMsiBoundFinishWait -Directory $observer -CollectionCutoffUtc $cutoff -LaunchDigest $launchDigest',
    '$waitOutcome = ''return''','state=unwind outcome=$waitOutcome completion=unproven','Write-P4kxMsiFinishStamp $stamps 7 wait $waitOutcome',
    'Native MSI Finish outer Collect::state=enter completion=unproven','Write-P4kxMsiFinishStamp $stamps 8 collect enter',
    '-Phase collect',"@('-Stage','CollectFinish')", "@('-LaunchDigest',`$launchDigest)",
    'Native MSI Finish outer Collect::state=returned completion=unproven','Write-P4kxMsiFinishStamp $stamps 9 collect return'
)
$offset=-1
foreach ($stage in $stages) {
    $next=$finishBody.IndexOf($stage,[StringComparison]::Ordinal)
    Assert-FeedbackWorkflow ($next -gt $offset) "Missing or out of order same-step Finish stage: $stage"
    $offset=$next
}
Assert-FeedbackWorkflow ($finishBody.Contains('. .github/scripts/msi-observer-finish-watchdog.ps1') -and
    $finishBody -cnotmatch 'Invoke-P4kxMsiHostedFinishWait|Invoke-P4kxMsiHostedFinishWatchdog|-MonitorPid|-Stage WaitFinish|check-msi\.ps1' -and
    $finishBody -cnotmatch 'observe-msi-finish-launch\.ps1|-Phase (launch|sample)|StartFinish|\$stamps [45] sample|\bcatch\b' -and
    [regex]::Matches($finishBody,'\bfinally\b').Count -eq 1) 'The original bound Wait and strict CollectFinish must run without a synchronous Sample or suppressed failure.'
$relay=Get-FeedbackWorkflowStep $verify 'Start independent MSI diagnostics'
Assert-FeedbackWorkflow ($relay.Contains('uses: ./.github/actions/msi-finish-relay') -and
    $relay.Contains("steps.msi-finish-relay-deps.outcome == 'success'") -and
    -not $relay.Contains('msi-launch') -and
    $verify.IndexOf($relay,[StringComparison]::Ordinal) -lt $verify.IndexOf($installer,[StringComparison]::Ordinal) -and
    $relay.Contains('continue-on-error: true') -and
    $relay.Contains('timeout-minutes: 1') -and
    -not $observerFinish.Contains('steps.msi-finish-relay') -and
    -not $finishBody.Contains('uploadArtifact')) 'Start optional MSI diagnostics before the original installer without network operations in the Finish step.'
$phaseAdapter=Get-Content -Raw -LiteralPath (Join-Path $Repository '.github/scripts/msi-observer-finish-phase.ps1')
Assert-FeedbackWorkflow ($phaseAdapter.Contains('[ValidateRange(1001,60000)][int]$Milliseconds=60000') -and
    $phaseAdapter.Contains('$Milliseconds - $cleanupMilliseconds - $clock.ElapsedMilliseconds') -and
    $phaseAdapter.Contains('$process.WaitForExit($remaining)') -and
    $phaseAdapter.Contains('$process.Kill($false)') -and
    $phaseAdapter.Contains('RedirectStandardOutput=') -and $phaseAdapter.Contains('RedirectStandardError=') -and
    $phaseAdapter -cnotmatch 'WaitForExit\(\)|\.Kill\(\$true\)|Invoke-P4kxPortalProcess|Start-Process\s+@start\s+-Wait') 'Local callers keep the original one-minute limit and may signal only their own process without waiting for child output EOF.'
Assert-FeedbackWorkflow (-not ($verify -match 'msi-finish-(observer-start|ready)|waiter-ready\.json|invoke-msi-finish-observation\.ps1|id: msi-finish-(start|wait|live)')) 'The native consumer must observe the bound supervisor without intervening workflow steps or a detached readiness handshake.'
$finishControl=Get-Content -Raw -LiteralPath (Join-Path $Repository '.github/scripts/msi-observer-finish-control.ps1')
$finishSupervisor=Get-Content -Raw -LiteralPath (Join-Path $Repository '.github/scripts/msi-observer-finish-supervisor.ps1')
Assert-FeedbackWorkflow ($finishControl.Contains("'msi-observer-finish-supervisor.ps1' ''") -and
    $finishSupervisor.Contains("'GITHUB_ENV','GITHUB_OUTPUT','GITHUB_PATH','GITHUB_STATE','GITHUB_STEP_SUMMARY'") -and
    $finishSupervisor.Contains('[Environment]::SetEnvironmentVariable($name, $null)') -and
    $observerRequest.Contains("'msi-observer-finish-phase.ps1','msi-observer-finish-stamps.ps1'")) 'The early supervisor must remain detached, clear expired step command files and bind its helper source.'
$liveScript=Get-Content -Raw -LiteralPath (Join-Path $Repository '.github/scripts/observe-msi-finish-launch.ps1')
Assert-FeedbackWorkflow ($liveScript -cnotmatch '\b(Start-Sleep|Start-Process|WaitForExit|Stop-Process|ProbeFinish)\b') 'Live sampling must use bounded observation of the original processes and journal.'
$firstCheckpoint=Get-FeedbackWorkflowStep $verify 'Preserve original MSI phase checkpoint 1'
$passive=Get-FeedbackWorkflowStep $verify 'Observe the original ARM64 MSI Registry capture'
$install=Get-FeedbackWorkflowStep $verify 'Observe the first original MSI install outcome'
$preFinishUpload=Get-FeedbackWorkflowStep $verify 'Upload original MSI phase diagnostics before Finish'
$deferredFinish=Get-FeedbackWorkflowStep $verify 'Defer the outer MSI Finish wait for manual diagnosis'
$expectedPreFinishPaths=@(
    '${{ env.P4KX_PACKAGE_TASK }}/installer-check/observer/runner-host.json',
    '${{ env.P4KX_PACKAGE_TASK }}/installer-check/observer/relay-status.json',
    '${{ env.P4KX_PACKAGE_TASK }}/installer-check/observer/finish-stamps/01.json',
    '${{ env.P4KX_PACKAGE_TASK }}/installer-check/observer/finish-stamps/02.json',
    '${{ env.P4KX_PACKAGE_TASK }}/installer-check/observer/finish-supervision/launch.json',
    '${{ env.P4KX_PACKAGE_TASK }}/installer-check/observer/checkpoints/01/checkpoint.json',
    '${{ env.P4KX_PACKAGE_TASK }}/installer-check/observer/checkpoints/02/checkpoint.json',
    '${{ env.P4KX_PACKAGE_TASK }}/installer-check/observer/checkpoints/03/checkpoint.json',
    '${{ env.P4KX_PACKAGE_TASK }}/installer-check/observer/checkpoints/03/installed-runtime.json',
    '${{ env.P4KX_PACKAGE_TASK }}/installer-check/observer/snapshots/01/caller-result.json',
    '${{ env.P4KX_PACKAGE_TASK }}/installer-check/observer/snapshots/02/caller-result.json',
    '${{ env.P4KX_PACKAGE_TASK }}/installer-check/observer/snapshots/03/caller-result.json',
    '${{ env.P4KX_PACKAGE_TASK }}/installer-check/observer/delays/02/delay-start.json',
    '${{ env.P4KX_PACKAGE_TASK }}/installer-check/observer/delays/02/delay-result.json'
)
$preFinishPaths=@([regex]::Matches($preFinishUpload,$uploadPathPattern) | ForEach-Object { $_.Groups[1].Value })
Assert-FeedbackWorkflow ($preFinishUpload.Contains("always() && !cancelled() && steps.msi-launch.outcome == 'success'") -and
    -not $preFinishUpload.Contains('matrix.') -and
    $preFinishUpload.Contains('actions/upload-artifact@cf430e030ddbb5b0abf93d22962f4752f3646cd9') -and
    $preFinishUpload.Contains('name: windows-msi-observer-${{ github.run_id }}-${{ github.run_attempt }}-${{ env.P4KX_TARGET }}-pre-finish') -and
    $preFinishUpload.Contains('if-no-files-found: warn') -and $preFinishUpload.Contains('overwrite: false') -and
    $preFinishUpload -cmatch '(?m)^        timeout-minutes: 1\r?$' -and
    $preFinishUpload -cmatch '(?m)^        continue-on-error: true\r?$' -and
    [string]::Join([char]10,$preFinishPaths) -ceq [string]::Join([char]10,$expectedPreFinishPaths)) 'Early diagnostics must cover both Windows targets and remain optional, immutable and limited to original phase metadata.'
$failedFinishRelay=Get-FeedbackWorkflowStep $verify 'Retain relay status after MSI Finish failure'
Assert-FeedbackWorkflow ($failedFinishRelay.Contains("always() && !cancelled() && steps.msi-finish.outcome != 'success' && steps.msi-finish.outputs.launch_digest != ''") -and
    $failedFinishRelay -cmatch '(?m)^        timeout-minutes: 1\r?$' -and
    $failedFinishRelay -cmatch '(?m)^        continue-on-error: true\r?$' -and
    $failedFinishRelay.Contains('Copy-P4kxMsiRelayStatus (Join-Path $observer ''finish-supervision/relay-status.json'')')) 'Capture the last bound relay status in the bounded Finish failure path.'
$finalUpload=Get-FeedbackWorkflowStep $verify 'Upload final original MSI lifecycle evidence'
Assert-FeedbackWorkflow ($passive.Contains('id: msi-passive-checkpoint') -and
    $passive.Contains("matrix.arch == 'arm64' && steps.msi-launch.outcome == 'success'") -and
    $passive.Contains('invoke-msi-observer.ps1 -Stage Snapshot') -and
    $passive.Contains('-Sequence 2 -WaitMilliseconds 0 -OriginalRawBoundary') -and
    $passive -cmatch '(?m)^        timeout-minutes: 1\r?$' -and
    $passive -cmatch '(?m)^        continue-on-error: true\r?$') 'The original Registry observation must stay optional, ARM64-only and bound to the already admitted lifecycle.'
Assert-FeedbackWorkflow ($install.Contains('id: msi-install-checkpoint') -and
    $install.Contains("always() && !cancelled() && steps.msi-launch.outcome == 'success'") -and
    -not $install.Contains('matrix.arch') -and
    $install.Contains('.github/scripts/write-msi-runner-host.ps1 -Directory $observer') -and
    $install.IndexOf('write-msi-runner-host.ps1',[StringComparison]::Ordinal) -lt $install.IndexOf('invoke-msi-observer.ps1',[StringComparison]::Ordinal) -and
    $install.Contains('invoke-msi-observer.ps1 -Stage Snapshot') -and
    $install.Contains('-Sequence 3 -WaitMilliseconds 0 -OriginalInstallBoundary') -and
    $install -cmatch '(?m)^        timeout-minutes: 1\r?$' -and
    $install -cmatch '(?m)^        continue-on-error: true\r?$') 'The first install outcome must remain a bounded optional observation on both native targets.'
$snapshotWorker=Get-Content -Raw -LiteralPath (Join-Path $Repository '.github/scripts/msi-observer-snapshot-worker.ps1')
Assert-FeedbackWorkflow ($snapshotWorker -cmatch 'if \(\$Finish -and -not \$state\.lifetime_ended[^\r\n]+\) \{\r?\n[^\r\n]+\r?\n\s+\$state=Stop-P4kxMsiObserverExpiredParent' -and
    $snapshotWorker -cmatch 'if \(-not \$OriginalBoundary -and \$state\.lifetime_ended -and \$env:GITHUB_ENV\)') 'Only Finish may stop an expired original parent while named passive boundaries cannot change workflow state.'
Assert-FeedbackWorkflow ($firstCheckpoint.Contains('id: msi-checkpoint-1') -and
    $firstCheckpoint.Contains("always() && !cancelled() && steps.msi-launch.outcome == 'success'") -and
    $firstCheckpoint.Contains("env.P4KX_MSI_OBSERVER_FINISHED != 'true'") -and
    $firstCheckpoint.Contains('invoke-msi-observer.ps1 -Stage Snapshot') -and $firstCheckpoint.Contains('-Sequence 1 -WaitMilliseconds 0') -and
    $firstCheckpoint -cmatch '(?m)^        timeout-minutes: 2\r?$' -and
    -not ($firstCheckpoint -match '(?m)^        continue-on-error:')) 'The original lifecycle requires its bounded immediate checkpoint.'
Assert-FeedbackWorkflow ($observerFinish.Contains('id: msi-finish') -and
    $finalUpload.Contains('id: msi-finish-evidence') -and
    $finalUpload.Contains("always() && !cancelled() && steps.msi-launch.outcome == 'success' && steps.msi-finish.outputs.launch_digest != ''") -and
    $finalUpload.Contains('name: windows-msi-observer-${{ github.run_id }}-${{ github.run_attempt }}-${{ env.P4KX_TARGET }}-final') -and
    $finalUpload.Contains('if-no-files-found: error') -and $finalUpload -cmatch '(?m)^        timeout-minutes: 1\r?$' -and
    -not $finalUpload.Contains('continue-on-error')) 'Original lifecycle evidence requires a bounded upload even when the terminal wait fails.'
Assert-FeedbackWorkflow ($finalUpload.Contains('actions/upload-artifact@cf430e030ddbb5b0abf93d22962f4752f3646cd9') -and
    -not ($finalUpload -match '(?m)^        (run|env):')) 'Terminal original evidence must use the pinned upload action.'
$finalPaths=@([regex]::Matches($finalUpload,$uploadPathPattern) | ForEach-Object { $_.Groups[1].Value })
$expectedFinalPaths=@(
    '${{ env.P4KX_PACKAGE_TASK }}/installer-check/observer/checkpoints/09/*',
    '${{ env.P4KX_PACKAGE_TASK }}/installer-check/observer/snapshots/09/*',
    '${{ env.P4KX_PACKAGE_TASK }}/installer-check/observer/finish-supervision/*',
    '${{ env.P4KX_PACKAGE_TASK }}/installer-check/observer/observer-result.json'
)
Assert-FeedbackWorkflow ([string]::Join([char]10,$finalPaths) -ceq [string]::Join([char]10,$expectedFinalPaths)) 'Final compact proof must contain exactly the original terminal checkpoint, bounded Finish progress and observer verdict.'
$observerPrefix='${{ env.P4KX_PACKAGE_TASK }}/installer-check/observer/'
foreach ($receipt in 'finish-supervision/launch.json','finish-supervision/relay-status.json','checkpoints/09/checkpoint.json','snapshots/09/caller-result.json') {
    $included=@($finalPaths | Where-Object { ($observerPrefix + $receipt) -clike $_ })
    Assert-FeedbackWorkflow ($included.Count -eq 1) "Final evidence must retain the original $receipt exactly once."
}
$localStages=@($installer,$firstCheckpoint,$passive,$install,$deferredFinish,$preFinishUpload,$observerFinish,$failedFinishRelay,$finalUpload)
$positions=@($localStages | ForEach-Object { $verify.IndexOf($_,[StringComparison]::Ordinal) })
for ($index=1; $index -lt $positions.Count; $index++) {
    Assert-FeedbackWorkflow ($positions[$index-1] -lt $positions[$index]) 'Preserve the original phase diagnostics before Finish and capture the failure relay status before the final upload.'
}
$comparisonAdmission=Get-FeedbackWorkflowStep $verify 'Publish common input identities before native execution'
Assert-FeedbackWorkflow ($comparisonAdmission.Contains("if: inputs.comparison-leg != ''") -and
    $comparisonAdmission.Contains('comparison-inputs.json') -and $comparisonAdmission.Contains('windows-build-*/msi-comparison-inputs.json') -and
    [regex]::Matches($comparisonAdmission,'(?m)^            \S').Count -eq 2) 'The manual comparison admits only common input identity records.'
$beforeTransfer=$verify.Substring(0,$verify.IndexOf($observerFinish,[StringComparison]::Ordinal)).Replace($preFinishUpload,'').Replace($comparisonAdmission,'')
Assert-FeedbackWorkflow (-not $beforeTransfer.Contains('uses: actions/upload-artifact@')) 'Only the original phase allowlist can transfer before native lifecycle validation.'
$defaultConsumer = $verify.Replace($deferredFinish, '')
Assert-FeedbackWorkflow (([regex]::Matches($defaultConsumer,'invoke-msi-observer\.ps1 -Stage Snapshot').Count -eq 3) -and
    -not ($defaultConsumer -match 'invoke-msi-observer\.ps1 -Stage Delay|\s-WaitMilliseconds [1-9]|-ScheduledDelay')) 'The default installer must not depend on a fixed observation wait.'
& (Join-Path $PSScriptRoot 'test-msi-deferred-finish-workflow.ps1') -Repository $Repository -ReadStep ${function:Get-FeedbackWorkflowStep}
$observerEntry=Get-Content -Raw -LiteralPath (Join-Path $Repository '.github/scripts/invoke-msi-observer.ps1')
Assert-FeedbackWorkflow ($observerEntry.Contains('Invoke-P4kxMsiObserverSnapshot $Directory 9 0 -Finish') -and
    $snapshotWorker.Contains('Assert-P4kxMsiObserverOriginalResult $request $handle $snapshot') -and
    $snapshotWorker.Contains('Write-P4kxMsiObserverProgress writeResult end')) 'Finish must use fixed sequence 09, bounded capture and original-result validation.'
$harmless=Get-Content -Raw -LiteralPath (Join-Path $Repository '.github/workflows/windows-msi-detached-control.yml')
$relayChecks=Get-FeedbackWorkflowStep $harmless 'Verify the independent Finish evidence relay without network'
$controlEvidence=Get-FeedbackWorkflowStep $harmless 'Preserve control completion and source-bound diagnostics'
Assert-FeedbackWorkflow ($relayChecks.Contains("'--test-reporter=tap'") -and
    $relayChecks.Contains('"--test-reporter-destination=$report"') -and
    $relayChecks.Contains('if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }') -and
    $controlEvidence.Contains('if: always()') -and
    $controlEvidence.Contains('${{ env.P4KX_CONTROL_TASK }}-relay/test-results.tap')) 'Retain the synthetic relay test report with the actual test exit status.'
$harmlessStart=Get-FeedbackWorkflowStep $harmless 'Start harmless tracked phase worker and leave its launcher'
$harmlessFinish=Get-FeedbackWorkflowStep $harmless 'Release and verify only the owned harmless worker'
Assert-FeedbackWorkflow ($harmlessStart.Contains('id: detached-start') -and
    $harmlessFinish.Contains("always() && steps.detached-start.outcome != '' && steps.detached-start.outcome != 'skipped'")) 'The harmless cleanup must run only after its worker launch step was attempted.'
$harmlessDelay=Get-FeedbackWorkflowStep $harmless 'Wait separately for harmless MSI split-delay control'
$harmlessVerify=Get-FeedbackWorkflowStep $harmless 'Verify harmless MSI split-delay control'
Assert-FeedbackWorkflow ($harmlessDelay.Contains('invoke-msi-observer.ps1 -Stage Delay') -and $harmlessDelay.Contains('-Sequence 2 -WaitMilliseconds 75000') -and
    $harmlessVerify.Contains('invoke-msi-split-delay-control.ps1 -Stage Verify')) 'The independent harmless split-delay diagnostic must remain executable.'
$entryWorkflow=Get-Content -Raw -LiteralPath (Join-Path $Repository '.github/workflows/release-windows.yml')
$delegation=[regex]::Match($entryWorkflow,'(?ms)^  verify:\r?\n.*\z').Value
Assert-FeedbackWorkflow ($delegation.Contains('needs: build') -and $delegation.Contains("needs.build.result == 'success'") -and
    $delegation.Contains('uses: ./.github/workflows/release-windows-execute.yml') -and $delegation.Contains('matrix: ${{ inputs.matrix }}')) 'Native verification lost its build-success admission or shared platform matrix.'

$uploads=@([regex]::Matches($verify,'(?ms)^      - uses: actions/upload-artifact@[^\r\n]+\r?\n.*?(?=^      - |\z)') |
    Where-Object {$_.Value.Contains('name: windows-package-logs-')})
Assert-FeedbackWorkflow ($uploads.Count -eq 1) 'Expected the existing diagnostic upload step.'
$upload=$uploads[0].Value
Assert-FeedbackWorkflow ($upload -cmatch '(?m)^        if: always\(\)\r?$') 'Diagnostic upload lost cancellation-aware always gating.'
Assert-FeedbackWorkflow ($upload -cmatch '(?m)^        timeout-minutes: 5\r?$') 'Diagnostic upload lacks its finite five-minute runner bound.'
Assert-FeedbackWorkflow ($upload.Contains('${{ env.P4KX_PACKAGE_TASK }}/installer-check/**/*.json') -and $verify.IndexOf($failedFinishRelay,[StringComparison]::Ordinal) -lt $verify.IndexOf($upload,[StringComparison]::Ordinal)) 'Failure relay status must be included in the existing diagnostic upload.'
$check=Get-Content -Raw -LiteralPath (Join-Path $Repository '.github/scripts/check-msi.ps1')
$gate=[regex]::Match($check,'(?m)^if \(\$AdmissionOnly\) \{\r?\n    Stop-P4kxMsiPhase \$diagnostics \$workerPhase\r?\n    return\r?\n\}')
Assert-FeedbackWorkflow ($gate.Success) 'Admission must close the actual worker and return at its read-only boundary.'
foreach($required in @('Assert-P4kxNativeHost $row','Get-P4kxMsiMetadata $Msi','Assert-P4kxMsiTransport $metadata','Get-P4kxMsiEmbeddedHelperDigest $Msi','Write-P4kxMsiDiagnosticInputs $PSBoundParameters')){
    $position=$check.IndexOf($required,[StringComparison]::Ordinal)
    Assert-FeedbackWorkflow ($position -ge 0 -and $position -lt $gate.Index) 'Admission returned before required native source or MSI input proof.'
}
foreach($excluded in @('New-P4kxRawMsiFixture $row','Get-P4kxRawMsiImage $fixture','New-Item -ItemType Directory -Path $profileFolder','Invoke-P4kxMsiexec $Arguments')){
    Assert-FeedbackWorkflow ($check.IndexOf($excluded,[StringComparison]::Ordinal) -gt ($gate.Index+$gate.Length)) 'Read-only admission reached the raw Registry fixture, profile or installer path.'
}
$evidence=Get-FeedbackWorkflowStep $verify 'Record executed release payload evidence'
Assert-FeedbackWorkflow ($evidence.Contains('id: msi-release-record') -and
    $evidence.Contains("steps.msi-finish.outcome == 'success' && steps.msi-finish-evidence.outcome == 'success'") -and
    -not ($evidence -match '(?m)^        continue-on-error:') -and
    $verify.IndexOf($finalUpload,[StringComparison]::Ordinal) -lt $verify.IndexOf($evidence,[StringComparison]::Ordinal)) 'Release runtime evidence requires the validated lifecycle and its successful terminal proof upload.'
$releaseUploads=@([regex]::Matches($verify,'(?ms)^      - uses: actions/upload-artifact@[^\r\n]+\r?\n.*?(?=^      - |\z)') |
    Where-Object {$_.Value.Contains('name: release-${{ matrix.target }}')})
Assert-FeedbackWorkflow ($releaseUploads.Count -eq 1) 'Expected one native release payload transfer.'
$releaseUpload=$releaseUploads[0].Value
Assert-FeedbackWorkflow ($releaseUpload.Contains("steps.msi-release-record.outcome == 'success'") -and
    -not ($releaseUpload -match '(?m)^        continue-on-error:') -and
    $verify.IndexOf($evidence,[StringComparison]::Ordinal) -lt $verify.IndexOf($releaseUpload,[StringComparison]::Ordinal) -and
    $verify.IndexOf($releaseUpload,[StringComparison]::Ordinal) -lt $verify.IndexOf($upload,[StringComparison]::Ordinal)) 'Transfer the admitted payload before the aggregate diagnostic upload.'
$diagnosticPaths=@(
    '/installer-check/**/*.log','/installer-check/**/*.json','/installer-check/**/*.jsonl',
    '/msi-admission/diagnostics/*.log','/msi-admission/diagnostics/*.json','/msi-admission/diagnostics/*.jsonl',
    '/contracts/msi-feedback-parent/**/*.log','/contracts/msi-feedback-parent/**/*.json','/contracts/msi-feedback-parent/**/*.jsonl'
)
foreach ($path in $diagnosticPaths) {
    Assert-FeedbackWorkflow ($upload.Contains(('${{ env.P4KX_PACKAGE_TASK }}' + $path))) 'The diagnostic artifact must retain original launch, checkpoints and admission evidence.'
}
'PASS: actual workflow keeps job/deadline/worker policies and independently bounds installer plus always-upload; no native execution.'
