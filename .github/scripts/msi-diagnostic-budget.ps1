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
Gives an acknowledged progress sample a bounded head start before a Product transaction.
#>
function Wait-P4kxMsiBoundary {
    param([string]$Name, [int]$EventNumber, [string]$TaskDirectory, [string]$WorkerDeadline)
    if ($Name -cnotin @('rollback','upgrade','same-version-native-replacement','same-version-amd64-replacement')) { return }
    $limit = 5500
    $timer = [Diagnostics.Stopwatch]::StartNew()
    try {
        # Preserve the full client wait, post-capture, cleanup and evidence allowance.
        $now = [DateTimeOffset]::UtcNow
        $budget = Get-P4kxMsiClientBudget $WorkerDeadline ($now.AddMilliseconds($limit))
        if ($budget.wait_ms -lt (Get-P4kxMsiClientBudget '').wait_ms) { return }
        $prefix = [IO.Path]::Combine($TaskDirectory, 'finish-relay', 'product-signals', [string]$EventNumber)
        $request = [IO.File]::Open("$prefix.wait", [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::Delete)
        $request.Dispose()
        while ($timer.ElapsedMilliseconds -lt $limit) {
            if ([IO.File]::Exists("$prefix.sent")) { return }
            [Threading.Thread]::Sleep(50)
        }
    } catch {
        Write-Warning "MSI progress signal unavailable at $Name. Continuing the original transaction." -WarningAction Continue
        return
    }
    Write-Warning "MSI progress upload unconfirmed at $Name. Continuing the original transaction." -WarningAction Continue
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
