$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'portal-process.ps1')
. (Join-Path $PSScriptRoot 'msi-acl-diagnostics.ps1')
. (Join-Path $PSScriptRoot 'msi-diagnostic-phase.ps1')
. (Join-Path $PSScriptRoot 'msi-diagnostic-budget.ps1')

function Get-P4kxMsiWorkerArguments {
    param([string]$Script, [System.Collections.IDictionary]$Parameters, [string]$Location, [string]$NativeDirectory)
    $arguments = [Collections.Generic.List[string]]::new()
    foreach ($value in @('-NoLogo','-NoProfile','-NonInteractive','-File',$Script)) { $arguments.Add($value) }
    foreach ($name in @('Target','Msi','NextMsi','NextVersion','UpgradeCode','OtherArchitectureMsi','FixtureDirectory','OutputDirectory','RegistryFixture','RegistryFixtureSha256','HelperExecutable','PreviousMsi','Scenario')) {
        if ($Parameters.Keys -contains $name) { $arguments.Add('-'+$name); $arguments.Add([string]$Parameters[$name]) }
    }
    if ($Parameters.Keys -contains 'AdmissionOnly' -and $Parameters['AdmissionOnly']) { $arguments.Add('-AdmissionOnly') }
    foreach ($value in @('-LifecycleWorker','-WorkerLocation',$Location,'-WorkerProcessDirectory',$NativeDirectory)) { $arguments.Add($value) }
    return ,$arguments.ToArray()
}

function Get-P4kxMsiDiagnosticInputs {
    param([System.Collections.IDictionary]$Parameters)
    $inputs = @()
    foreach ($name in @('Msi','NextMsi','OtherArchitectureMsi','PreviousMsi','RegistryFixture','HelperExecutable')) {
        if ($Parameters.Keys -notcontains $name -or -not $Parameters[$name]) { continue }
        $inputs += @{role=$name; sha256=(Get-FileHash -LiteralPath $Parameters[$name] -Algorithm SHA256).Hash.ToLowerInvariant()}
    }
    $fixtures = @(Get-ChildItem -LiteralPath $Parameters['FixtureDirectory'] -File)
    if ($fixtures.Count -gt 32) { throw 'MSI synthetic fixture inventory exceeds its bound.' }
    foreach ($file in $fixtures) { $inputs += @{role='synthetic-fixture'; name=$file.Name; sha256=(Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash.ToLowerInvariant()} }
    return $inputs
}

function Write-P4kxMsiDiagnosticInputs {
    param([System.Collections.IDictionary]$Parameters, [string]$Directory)
    $inputs = @(Get-P4kxMsiDiagnosticInputs $Parameters)
    @{schema=1; role='native-msi-diagnostic-inputs'; revision=$env:GITHUB_SHA; run=$env:GITHUB_RUN_ID; attempt=$env:GITHUB_RUN_ATTEMPT; target=$Parameters['Target']; inputs=$inputs} |
        ConvertTo-Json -Depth 6 | Set-Content -LiteralPath (Join-Path $Directory 'diagnostic-inputs.json') -Encoding utf8NoBOM
}

function Get-P4kxMsiDiagnosticSources {
    param([string]$ScriptDirectory)
    $sources = @()
    foreach ($name in @('check-msi.ps1','msi-diagnostic-runner.ps1','msi-diagnostic-budget.ps1','msi-diagnostic-phase.ps1','msi-diagnostic-utf8.ps1','evidence-scalars.ps1','portal-process.ps1','package-process.ps1','package-command-observation.ps1','msi-path-verification.ps1','msi-path-evidence.ps1','msi-path-fixture.ps1','msi-raw-fixture.ps1','msi-installation.ps1','msi-invocation.ps1','msi-database.ps1','msi-package-code.ps1','msi-transport-contract.ps1','msi-embedded-helper.ps1','msi-transition.ps1','msi-installed-state.ps1','msi-acl-diagnostics.ps1','msi-state-evidence.ps1','msi-runtime-evidence.ps1','windows-package-inputs.ps1','native-application-binaries.ps1','windows-runtime.ps1','check-package-runtime.ps1')) {
        $sources += @{name=$name; sha256=(Get-FileHash -LiteralPath (Join-Path $ScriptDirectory $name) -Algorithm SHA256).Hash.ToLowerInvariant()}
    }
    return $sources
}

function Write-P4kxMsiDiagnosticSources {
    param([System.Collections.IDictionary]$Parameters, [string]$ScriptDirectory, [string]$Directory)
    $sources = @(Get-P4kxMsiDiagnosticSources $ScriptDirectory)
    @{schema=1; role='native-msi-diagnostic-sources'; revision=$env:GITHUB_SHA; run=$env:GITHUB_RUN_ID; attempt=$env:GITHUB_RUN_ATTEMPT; target=$Parameters['Target']; process_arch=[Runtime.InteropServices.RuntimeInformation]::ProcessArchitecture.ToString(); sources=$sources} |
        ConvertTo-Json -Depth 6 | Set-Content -LiteralPath (Join-Path $Directory 'diagnostic-sources.json') -Encoding utf8NoBOM
}

function Invoke-P4kxMsiDiagnosticWorker {
    param([string]$Script, [System.Collections.IDictionary]$Parameters, [scriptblock]$OnProgress)
    if (-not $IsWindows -or $env:GITHUB_ACTIONS -cne 'true' -or $env:RUNNER_ENVIRONMENT -cne 'github-hosted') { throw 'MSI verification requires a disposable native Windows runner.' }
    if ((Get-Location).Provider.Name -cne 'FileSystem') { throw 'MSI worker requires a filesystem PowerShell location.' }
    $admissionOnly = $Parameters.Keys -contains 'AdmissionOnly' -and [bool]$Parameters['AdmissionOnly']
    $window = New-P4kxMsiWorkerWindow $env:P4KX_MSI_DIAGNOSTIC_DEADLINE_UTC $admissionOnly
    $workerEnvironment = @{P4KX_MSI_WORKER_DEADLINE_UTC=$window.deadline_utc}
    $output = [IO.Path]::GetFullPath($Parameters['OutputDirectory'])
    $directory = Join-Path $output 'diagnostics'
    New-Item -ItemType Directory -Path $directory -ErrorAction Stop | Out-Null
    $arguments = Get-P4kxMsiWorkerArguments $Script $Parameters (Get-Location).ProviderPath ([IO.Directory]::GetCurrentDirectory())
    $observation = @{}
    $timer = [Diagnostics.Stopwatch]::StartNew()
    $result=$null; $failure=$null; $journal=$null; $inspectionFailure=$null
    $startRole = if ($admissionOnly) {'native-msi-admission-start'} else {'native-msi-diagnostic-start'}
    @{schema=1;role=$startRole;revision=$env:GITHUB_SHA;run=$env:GITHUB_RUN_ID;attempt=$env:GITHUB_RUN_ATTEMPT;
        target=$Parameters['Target'];process_arch=[Runtime.InteropServices.RuntimeInformation]::ProcessArchitecture.ToString();
        deadline_utc=$env:P4KX_MSI_DIAGNOSTIC_DEADLINE_UTC;worker_deadline_utc=$window.deadline_utc;budget_ms=$window.budget_ms;parent_pid=$PID;
        worker_script=[IO.Path]::GetFileName($Script);worker_sha256=(Get-FileHash -LiteralPath $Script -Algorithm SHA256).Hash.ToLowerInvariant();
        completed_success=$false;native_completion_unproven=$true;mutation_authority=$false} |
        ConvertTo-Json -Depth 4 | Set-Content -LiteralPath (Join-Path $directory 'diagnostic-start.json') -Encoding utf8NoBOM
    try {
        $milliseconds = Get-P4kxMsiRemainingBudget $window.deadline_utc
        $deadline = ConvertFrom-P4kxMsiBudgetTimestamp $window.deadline_utc
        $result = Invoke-P4kxPortalProcess (Get-Process -Id $PID).Path $arguments $directory 'lifecycle-worker' -Milliseconds $milliseconds -MaximumBytes 4MB -Environment $workerEnvironment -Observation $observation -OnProgress $OnProgress -DeadlineUtc $deadline
        if ([DateTimeOffset]::UtcNow -gt $deadline) { throw 'Native MSI worker returned after its original deadline.' }
        if ($result.exit_code -ne 0) {
            $detail = Get-P4kxMsiAclFailureDetail $result.stderr
            throw "Native MSI worker exited $($result.exit_code); see captured diagnostics.$detail"
        }
    } catch { $failure=$_.Exception }
    try { $journal=Read-P4kxMsiPhaseJournal (Join-Path $directory 'phase-journal.jsonl') } catch { $inspectionFailure=$_.Exception }
    $proven = $null -eq $failure -and $null -eq $inspectionFailure -and $null -ne $result -and $result.exit_code -eq 0 -and
        $journal.present -and $journal.complete -and $journal.terminal -ceq 'end' -and $journal.active.Count -eq 0
    $persistenceFailure=$null
    try {
        $resultRole = if ($admissionOnly) {'native-msi-admission-result'} else {'native-msi-diagnostic-result'}
        $lifecycleComplete = $proven -and -not $admissionOnly
        $receipt = @{schema=1; role=$resultRole; revision=$env:GITHUB_SHA; run=$env:GITHUB_RUN_ID; attempt=$env:GITHUB_RUN_ATTEMPT; target=$Parameters['Target'];
            deadline_utc=$env:P4KX_MSI_DIAGNOSTIC_DEADLINE_UTC; worker_deadline_utc=$window.deadline_utc; budget_ms=$window.budget_ms; elapsed_ms=$timer.ElapsedMilliseconds;
            worker=$observation; completed_success=$lifecycleComplete; native_completion_unproven=(-not $lifecycleComplete);
            worker_result_returned=($null -ne $result); mutation_authority=$false;
            journal=$journal; journal_invalid=($null -ne $inspectionFailure)}
        if ($admissionOnly) { $receipt.admission_passed = $proven }
        $receipt | ConvertTo-Json -Depth 7 | Set-Content -LiteralPath (Join-Path $directory 'diagnostic-result.json') -Encoding utf8NoBOM
    } catch { $persistenceFailure=$_.Exception }
    $diagnosticFailures=[Collections.Generic.List[Exception]]::new()
    foreach($originalFailure in @($failure,$inspectionFailure,$persistenceFailure)){if($null -ne $originalFailure){$diagnosticFailures.Add($originalFailure)}}
    if($diagnosticFailures.Count -gt 1){throw [AggregateException]::new('MSI worker, journal or result persistence failed.',$diagnosticFailures)}
    if($diagnosticFailures.Count -eq 1){throw $diagnosticFailures[0]}
    if (-not $proven) { throw 'MSI worker completion lacks a complete successful diagnostic journal.' }
}

function Assert-P4kxMsiClosedJournal {
    param($Request, $Result, [string]$Snapshot)
    $events = [Collections.Generic.List[hashtable]]::new()
    $journal = Read-P4kxMsiPhaseJournal (Join-Path $Snapshot 'phase-journal.jsonl') -ObservedEvents $events
    if (-not $journal.present -or -not $journal.complete -or $journal.active.Count -ne 0 -or $journal.terminal -cne 'end') { throw 'Original worker journal is not closed and successful.' }
    if (![object]::Equals($Result.journal.present, $true) -or ![object]::Equals($Result.journal.complete, $true) -or
        ($Result.journal.events -isnot [int] -and $Result.journal.events -isnot [long]) -or
        $Result.journal.events -ne $journal.events -or $Result.journal.active -isnot [array] -or
        $Result.journal.active.Count -ne 0 -or ![object]::Equals($Result.journal.terminal, $journal.terminal)) {
        throw 'Original worker result and original journal disagree.'
    }
    $row = Get-P4kxPlatform -Target $Request.target
    if (@($events | Where-Object { $_.target -cne $Request.target -or $_.process_arch -ine $row.runner_arch }).Count -ne 0) { throw 'Original worker phase CPU or target differs.' }
    if ($Request.mode -ceq 'Lifecycle') {
        foreach ($event in $events) {
            if ($event.status -ceq 'end' -and $event.phase -clike 'runtime/*' -and
                $event.Contains('native_client') -and $event.native_client.exit_code -ne 0) {
                throw "Package command $($event.phase) exited with $($event.native_client.exit_code)."
            }
        }
        $workers = @($events | Where-Object phase -CEQ 'worker')
        $cleanup = @($events | Where-Object phase -CEQ 'final-cleanup')
        if ($workers.Count -ne 2 -or $events[0].phase -cne 'worker' -or $events[0].parent -ne 0 -or
            $events[-1].phase -cne 'worker' -or $cleanup.Count -ne 2 -or $cleanup[0].parent -ne $events[0].id -or
            $events[-2].phase -cne 'final-cleanup' -or $events[-2].status -cne 'end' -or
            @($events | Where-Object status -CEQ 'error').Count) { throw 'Original installer cleanup completion is unproven.' }
    }
}

function Assert-P4kxMsiWorkerFields($Record, [hashtable]$Expected, [string]$Section) {
    if ($Record -isnot [Collections.IDictionary]) { throw "Expected an object in the original worker result at $Section." }
    foreach ($field in $Expected.Keys) {
        if (![object]::Equals($Record[$field], $Expected[$field])) {
            throw "Original worker result differs at $Section.$field."
        }
    }
}

function Assert-P4kxMsiWorkerResult {
    param($Request, [int]$ParentPid, [string]$Snapshot, $diagnosticStart, $result)
    $identity = @{mutation_authority=$false}
    foreach ($field in 'revision','run','attempt','target','deadline_utc') {
        if ($Request.$field -isnot [string]) { throw "Missing original request field $field." }
        $identity[$field] = $Request.$field
    }
    Assert-P4kxMsiWorkerFields $diagnosticStart ($identity + @{
        role='native-msi-diagnostic-start'; completed_success=$false; native_completion_unproven=$true
        worker_script=$Request.script; worker_sha256=$Request.script_sha256
    }) 'start'
    Assert-P4kxMsiWorkerFields $result ($identity + @{
        role='native-msi-diagnostic-result'; completed_success=$true; native_completion_unproven=$false
        journal_invalid=$false; worker_result_returned=$true
    }) 'result'
    Assert-P4kxMsiWorkerFields $result.worker @{
        started=$true; exited=$true; timed_out=$false; signal_contract='direct-process-only'
    } 'worker'
    foreach ($number in ($diagnosticStart.schema, $result.schema, $diagnosticStart.parent_pid,
        $result.worker.pid, $result.worker.exit_code, $diagnosticStart.budget_ms, $result.budget_ms, $result.elapsed_ms)) {
        if ($number -isnot [int] -and $number -isnot [long]) { throw 'Original worker result requires integer counters.' }
    }
    if ($diagnosticStart.schema -ne 1 -or $result.schema -ne 1 -or $diagnosticStart.parent_pid -ne $ParentPid -or
        $result.worker.pid -le 0 -or $result.worker.pid -eq $ParentPid -or $result.worker.exit_code -ne 0 -or
        $diagnosticStart.budget_ms -ne $result.budget_ms -or $result.budget_ms -le 0 -or $result.budget_ms -gt 600000) {
        throw 'Original worker result is incomplete, failed or outside its existing allowance.'
    }
    Assert-P4kxMsiClosedJournal $Request $result $Snapshot
}
