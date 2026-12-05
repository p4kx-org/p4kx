$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'platform-contract.ps1')
. (Join-Path $PSScriptRoot 'msi-diagnostic-runner.ps1')

function Get-P4kxForegroundDigest([string]$Path) {
    (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

function Read-P4kxForegroundRecord([string]$Path) {
    $text = Read-P4kxMsiDiagnosticUtf8 $Path 256KB 'Foreground MSI receipt exceeds its byte bound.'
    $record = ConvertFrom-Json -InputObject $text -NoEnumerate -AsHashtable -Depth 12 -DateKind String
    if ($record -isnot [Collections.IDictionary]) { throw 'Expected a foreground MSI record.' }
    return $record
}

function Assert-P4kxForegroundIdentity($Record, [string]$Role, [string]$Attempt) {
    if (($Record.schema -isnot [int] -and $Record.schema -isnot [long]) -or
        $Record.schema -ne 1 -or ![object]::Equals($Record.role, $Role)) { throw "Expected a version 1 $Role receipt." }
    $expected = @{revision=$env:GITHUB_SHA; run=$env:GITHUB_RUN_ID; attempt=$Attempt; target=$env:P4KX_TARGET}
    foreach ($key in $expected.Keys) {
        if (-not $expected[$key] -or ![object]::Equals($Record[$key], $expected[$key])) { throw "$Role differs at $key." }
    }
}

function Assert-P4kxForegroundInventory($Actual, $Expected, [string]$Kind) {
    if ($Actual -isnot [array] -or $Actual.Count -ne $Expected.Count) { throw "Incomplete MSI $Kind inventory." }
    foreach ($entry in $Expected) {
        $matches = @($Actual | Where-Object { [object]::Equals($_.role, $entry.role) -and [object]::Equals($_.name, $entry.name) })
        if ($matches.Count -ne 1 -or ![object]::Equals($matches[0].sha256, $entry.sha256)) {
            throw "Changed, missing or duplicate MSI $Kind digest for $($entry.role) $($entry.name)."
        }
    }
}

function Get-P4kxForegroundAdmission(
    [string]$Invocation, $Parameters, [switch]$IncludeWorker,
    [string]$Attempt = $env:GITHUB_RUN_ATTEMPT
) {
    $row = Get-P4kxPlatform -Target $env:P4KX_TARGET
    $required = @('Target','Msi','NextMsi','NextVersion','UpgradeCode','OtherArchitectureMsi',
        'FixtureDirectory','OutputDirectory','RegistryFixture','RegistryFixtureSha256','HelperExecutable','Scenario')
    if ($Parameters.Scenario -cnotin 'Path','Product') { throw 'Expected a Path or Product scenario.' }
    if ($row.arch -ceq 'amd64') { $required += 'PreviousMsi' }
    if ($Parameters.Target -cne $row.target -or $Parameters.Count -ne $required.Count -or
        @($required | Where-Object { -not $Parameters[$_] }).Count) {
        throw 'Foreground MSI requires exactly the native lifecycle inputs.'
    }
    $inputs = @(Get-P4kxMsiDiagnosticInputs $Parameters)
    $sources = @(Get-P4kxMsiDiagnosticSources $PSScriptRoot)
    $digests = [ordered]@{invocation=Get-P4kxForegroundDigest $Invocation}
    $directories = @('feedback')
    if ($IncludeWorker) { $directories += 'diagnostics' }
    foreach ($directory in $directories) {
        $base = Join-Path $Parameters.OutputDirectory $directory
        foreach ($kind in @('inputs','sources')) {
            $path = Join-Path $base "diagnostic-$kind.json"
            $record = Read-P4kxForegroundRecord $path
            Assert-P4kxForegroundIdentity $record "native-msi-diagnostic-$kind" $Attempt
            if ($kind -ceq 'sources') {
                if ($record.process_arch -isnot [string] -or $record.process_arch -ine $row.runner_arch) { throw 'MSI source CPU differs.' }
                Assert-P4kxForegroundInventory $record.sources $sources $kind
            } else { Assert-P4kxForegroundInventory $record.inputs $inputs $kind }
            $digests["$directory-$kind"] = Get-P4kxForegroundDigest $path
        }
    }
    return $digests
}

function Get-P4kxForegroundProof(
    [string]$Invocation, $Parameters, [int]$ParentPid, [string]$Began, [string]$Returned,
    [string]$Attempt = $env:GITHUB_RUN_ATTEMPT,
    [string]$AdmissionDeadline = $env:P4KX_MSI_DIAGNOSTIC_DEADLINE_UTC
) {
    $digests = Get-P4kxForegroundAdmission $Invocation $Parameters -IncludeWorker -Attempt $Attempt
    $output = $Parameters.OutputDirectory
    $directory = Join-Path $output 'diagnostics'
    $start = Read-P4kxForegroundRecord (Join-Path $directory 'diagnostic-start.json')
    $result = Read-P4kxForegroundRecord (Join-Path $directory 'diagnostic-result.json')
    Assert-P4kxForegroundIdentity $start 'native-msi-diagnostic-start' $Attempt
    Assert-P4kxForegroundIdentity $result 'native-msi-diagnostic-result' $Attempt
    $request = @{
        revision=$env:GITHUB_SHA; run=$env:GITHUB_RUN_ID; attempt=$Attempt
        target=$env:P4KX_TARGET; deadline_utc=$AdmissionDeadline; mode='Lifecycle'
        script='check-msi.ps1'; script_sha256=Get-P4kxForegroundDigest (Join-Path $PSScriptRoot 'check-msi.ps1')
    }
    Assert-P4kxMsiWorkerResult $request $ParentPid $directory $start $result
    $row = Get-P4kxPlatform -Target $request.target
    $deadline = ConvertFrom-P4kxMsiBudgetTimestamp $start.worker_deadline_utc
    $begin = ConvertFrom-P4kxMsiBudgetTimestamp $Began
    $end = ConvertFrom-P4kxMsiBudgetTimestamp $Returned
    if ($ParentPid -le 0 -or $start.process_arch -isnot [string] -or $start.process_arch -ine $row.runner_arch -or
        ![object]::Equals($start.worker_deadline_utc, $result.worker_deadline_utc) -or
        $deadline -gt (ConvertFrom-P4kxMsiBudgetTimestamp $request.deadline_utc) -or
        $deadline.AddMilliseconds(-$start.budget_ms) -lt $begin -or $end -lt $begin -or $end -gt $deadline -or
        $result.elapsed_ms -lt 0 -or $result.elapsed_ms -gt $start.budget_ms) {
        throw 'Foreground MSI host, return time or worker allowance differs.'
    }
    $files = @('diagnostics/diagnostic-start.json','diagnostics/diagnostic-result.json',
        'diagnostics/phase-journal.jsonl','installer.json')
    if ($Parameters.Scenario -ceq 'Product') { $files += 'installed/runtime.json' }
    foreach ($file in $files) {
        $digests[$file] = Get-P4kxForegroundDigest (Join-Path $output $file)
    }
    return [ordered]@{
        schema=1; role='native-msi-foreground'; revision=$request.revision; run=$request.run; attempt=$request.attempt
        scenario=$Parameters.Scenario; deadline_utc=$request.deadline_utc
        target=$request.target; process_arch=$start.process_arch; parent_pid=$ParentPid; worker_pid=$result.worker.pid
        began_utc=$Began; returned_utc=$Returned; worker_deadline_utc=$start.worker_deadline_utc
        exit_code=$result.worker.exit_code; events=$result.journal.events; completed_success=$true; sha256=$digests
    }
}

function Read-P4kxBoundForegroundProof([string]$Invocation, $Parameters, [string]$ExpectedProofSha256) {
    $path = Join-Path $Parameters.OutputDirectory 'foreground-proof.json'
    if ($ExpectedProofSha256 -cne (Get-P4kxForegroundDigest $path)) { throw 'Foreground MSI proof digest differs.' }
    $proof = Read-P4kxForegroundRecord $path
    Assert-P4kxForegroundIdentity $proof 'native-msi-foreground' $env:GITHUB_RUN_ATTEMPT
    $actual = Get-P4kxForegroundProof $Invocation $Parameters $proof.parent_pid $proof.began_utc $proof.returned_utc
    if (($proof | ConvertTo-Json -Compress -Depth 5) -cne ($actual | ConvertTo-Json -Compress -Depth 5)) {
        throw 'Foreground MSI evidence changed after the original return.'
    }
    return $actual
}

function New-P4kxForegroundProgress([hashtable]$State) {
    # Only one console write may be pending. Pipe backpressure must never delay the worker watchdog.
    $writer = [Console].GetMethod('WriteLine',[type[]]@([object])).CreateDelegate([Action[object]])
    $state.pending = [Threading.Tasks.Task]::CompletedTask
    $emit = {
        param($Event)
        if (-not $state.pending.IsCompletedSuccessfully) { return }
        $line = "[P4KX-MSI] seq=$($Event.sequence) phase=$($Event.phase) status=$($Event.status) elapsed_ms=$($Event.elapsed_ms)"
        $state.pending = [Threading.Tasks.Task]::Factory.StartNew($writer,[object]$line,
            [Threading.CancellationToken]::None,[Threading.Tasks.TaskCreationOptions]::None,[Threading.Tasks.TaskScheduler]::Default)
    }.GetNewClosure()
    return New-P4kxMsiPhaseForwarder -OnEvent $emit
}
