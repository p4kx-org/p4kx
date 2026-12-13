$ErrorActionPreference='Stop'

function ConvertFrom-P4kxMsiBudgetTimestamp([string]$Value) {
    $timestamp=[DateTimeOffset]::MinValue
    if(-not [DateTimeOffset]::TryParseExact($Value,'o',[Globalization.CultureInfo]::InvariantCulture,[Globalization.DateTimeStyles]::None,[ref]$timestamp)){
        throw 'Missing or invalid native MSI diagnostic deadline.'
    }
    return $timestamp
}
function Get-P4kxMsiRemainingBudget {
    param([string]$Deadline,[DateTimeOffset]$Now=[DateTimeOffset]::UtcNow)
    $timestamp=ConvertFrom-P4kxMsiBudgetTimestamp $Deadline
    $remaining=[Math]::Floor(($timestamp-$Now).TotalMilliseconds)
    if($remaining -le 0 -or $remaining -gt 35*60*1000){throw 'Native MSI diagnostic deadline expired or exceeds its job budget.'}
    return [long]$remaining
}
function Get-P4kxMsiWorkerBudget {
    param([string]$Deadline,[DateTimeOffset]$Now=[DateTimeOffset]::UtcNow)
    return [int][Math]::Min(600000,(Get-P4kxMsiRemainingBudget $Deadline $Now))
}
function New-P4kxMsiWorkerWindow {
    param([string]$Deadline,[bool]$AdmissionOnly,[DateTimeOffset]$Now=[DateTimeOffset]::UtcNow)
    $milliseconds=Get-P4kxMsiWorkerBudget $Deadline $Now
    if ($AdmissionOnly) { $milliseconds=[Math]::Min($milliseconds,90000) }
    return @{budget_ms=$milliseconds;deadline_utc=$Now.AddMilliseconds($milliseconds).ToString('o')}
}

function Get-P4kxMsiRawFixtureBudget {
    param([string]$WorkerDeadline,[DateTimeOffset]$Now=[DateTimeOffset]::UtcNow)
    $remaining=Get-P4kxMsiRemainingBudget $WorkerDeadline $Now
    $cleanupMilliseconds=5000
    $evidenceMilliseconds=5000
    $captureMilliseconds=$remaining-$cleanupMilliseconds-$evidenceMilliseconds
    if ($captureMilliseconds -le 0) { throw 'Raw Registry fixture cannot fit execution, owned-process cleanup and evidence in the original worker deadline.' }
    return @{capture_ms=[int]$captureMilliseconds;cleanup_ms=$cleanupMilliseconds}
}

function Get-P4kxMsiClientBudget {
    param([string]$WorkerDeadline,[DateTimeOffset]$Now=[DateTimeOffset]::UtcNow)
    $waitMilliseconds = 300000
    $cleanupMilliseconds = 5000
    if ($WorkerDeadline) {
        $rawBudget = Get-P4kxMsiRawFixtureBudget $WorkerDeadline $Now
        $postCaptureExecutionMilliseconds = 5000
        $waitMilliseconds = [Math]::Min($waitMilliseconds, $rawBudget.capture_ms - $postCaptureExecutionMilliseconds)
        $cleanupMilliseconds = $rawBudget.cleanup_ms
        if ($waitMilliseconds -le 0) { throw 'MSI client cannot fit execution and post-capture in the original worker deadline.' }
    }
    return @{wait_ms=$waitMilliseconds;cleanup_ms=$cleanupMilliseconds}
}

<#
.SYNOPSIS
Lists Product operations eligible for a pre-launch observation on this host.
#>
function Get-P4kxMsiBoundaryNames([string]$Target) {
    if ($Target -cnotin 'x86_64-pc-windows-msvc','aarch64-pc-windows-msvc') { return }
    if ($Target -ceq 'x86_64-pc-windows-msvc') { 'historical-uninstall' }
    'install','rollback','upgrade','downgrade-blocked'
    if ($Target -ceq 'aarch64-pc-windows-msvc') {
        'same-version-native-replacement','same-version-amd64-replacement'
    }
}

function Get-P4kxMsiBoundaryDecision {
    param([int]$EventNumber, [string]$WorkerDeadline)
    if ($env:P4KX_MSI_BOUNDARIES -cne '1' -or !$WorkerDeadline) { return @{status='unavailable';sample=$null} }
    $limit = 5500
    $timer = [Diagnostics.Stopwatch]::StartNew()
    # Only spend spare time above the full client, post-capture and cleanup allowances.
    try { $budget = Get-P4kxMsiClientBudget $WorkerDeadline ([DateTimeOffset]::UtcNow.AddMilliseconds($limit)) }
    catch { return @{status='skipped-budget';sample=$null} }
    if ($budget.wait_ms -lt (Get-P4kxMsiClientBudget '').wait_ms) { return @{status='skipped-budget';sample=$null} }
    $directory = [IO.Path]::Combine($env:P4KX_PACKAGE_TASK, 'finish-relay', 'product-signals')
    $request = [IO.File]::Open([IO.Path]::Combine($directory,"$EventNumber.wait"), [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::Delete)
    $request.Dispose()
    while ($timer.ElapsedMilliseconds -lt $limit) {
        foreach ($file in [IO.Directory]::EnumerateFiles($directory, "$EventNumber.sent-*")) {
            if ([IO.Path]::GetFileName($file) -cmatch "^$EventNumber\.sent-([1-9]|[1-5][0-9]|6[0-4])\z" -and
                $timer.ElapsedMilliseconds -lt $limit) {
                return @{status='confirmed';sample=[int]$Matches[1]}
            }
        }
        [Threading.Thread]::Sleep(50)
    }
    return @{status='expired';sample=$null}
}

<#
.SYNOPSIS
Records whether the observer acknowledged this exact journal event within the spare budget.
#>
function Wait-P4kxMsiBoundary {
    param([string]$Name, [hashtable]$Diagnostics, [string]$WorkerDeadline)
    if ($Name -cnotin @(Get-P4kxMsiBoundaryNames $Diagnostics.target)) { return }
    $number = $Diagnostics.sequence
    try { $decision = Get-P4kxMsiBoundaryDecision $number $WorkerDeadline }
    catch { $decision = @{status='unavailable';sample=$null} }
    try {
        $decision.utc_ms = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
        $decision.sequence = $number
        $path = [IO.Path]::Combine([IO.Path]::GetDirectoryName($Diagnostics.journal), "product-boundary-$number.json")
        $bytes = [Text.Encoding]::UTF8.GetBytes(($decision | ConvertTo-Json -Compress))
        $stream = [IO.File]::Open($path, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::None)
        try { $stream.Write($bytes) } finally { $stream.Dispose() }
    } catch {
        Write-Warning "MSI progress decision unavailable at $Name. Continuing the original transaction." -WarningAction Continue
    }
}

function New-P4kxMsiStepBudget {
    param([string]$Deadline,[DateTimeOffset]$Now=[DateTimeOffset]::UtcNow)
    $remaining=Get-P4kxMsiRemainingBudget $Deadline $Now
    $minutes=[int][Math]::Min(12,[Math]::Floor($remaining/60000))
    if($minutes -le 0){throw 'Native MSI installer step has less than one whole minute remaining.'}
    $observerFinishMinutes=$minutes+1
    return @{
        deadline_utc=$Deadline;computed_at_utc=$Now.ToString('o');minutes=$minutes
        observer_finish_minutes=$observerFinishMinutes;observer_finish_with_collection_minutes=($observerFinishMinutes+1)
    }
}
function Assert-P4kxMsiStepAdmission {
    param([string]$Deadline,[string]$Minutes,[string]$ComputedAt,[DateTimeOffset]$Now=[DateTimeOffset]::UtcNow)
    if($Minutes -cnotmatch '\A(?:[1-9]|1[0-2])\z'){throw 'Invalid native MSI installer step allowance.'}
    $computed=ConvertFrom-P4kxMsiBudgetTimestamp $ComputedAt
    if($computed -gt $Now){throw 'Native MSI installer step preparation is from the future.'}
    $prepared=New-P4kxMsiStepBudget $Deadline $computed
    if([int]$Minutes -ne $prepared.minutes){throw 'Native MSI installer step allowance differs from its original preparation.'}
    $remaining=Get-P4kxMsiRemainingBudget $Deadline $Now
    if([long]$Minutes*60000 -gt $remaining){throw 'Native MSI installer step preparation is stale; allowance no longer fits its original deadline.'}
}
