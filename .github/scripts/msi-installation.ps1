$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'msi-database.ps1')
. (Join-Path $PSScriptRoot 'msi-diagnostic-budget.ps1')
. (Join-Path $PSScriptRoot 'msi-diagnostic-phase.ps1')
. (Join-Path $PSScriptRoot 'msi-invocation.ps1')
. (Join-Path $PSScriptRoot 'msi-path.ps1')

<#
.SYNOPSIS
Starts the configured MSI process.
#>
function Start-P4kxMsiProcess {
    param($StartInfo)
    return [Diagnostics.Process]::Start($StartInfo)
}

function Start-P4kxMsiInvocationPhase {
    param([hashtable]$Diagnostics, [string]$Name, [hashtable]$NativeClient)
    if ($null -eq $Diagnostics) { return }
    return Start-P4kxMsiPhase $Diagnostics "msiexec/$Name" -NativeClient $NativeClient -RequiredCleanup
}

function Invoke-P4kxMsiexec {
    param([string[]]$Arguments, [string]$Log, [int]$ExpectedCode = 0, $RawFixture = $null, [hashtable]$Diagnostics, [string]$ProductBoundary, [switch]$PackageUI)
    $phase = Start-P4kxMsiInvocationPhase $Diagnostics 'pre-capture'
    try {
        if ($null -ne $RawFixture) { Assert-P4kxMsiMutationReady $RawFixture }
        $start = New-P4kxMsiexecStartInfo -Arguments $Arguments -Log $Log -PackageUI:$PackageUI
        $pathBefore = Get-P4kxUserPathState
        $rawBefore = if ($null -ne $RawFixture) { Get-P4kxRawMsiImage $RawFixture } else { $null }
    } catch {
        Stop-P4kxMsiPhase $Diagnostics $phase -Failure $_.Exception -RequiredCleanup
        throw
    }
    Stop-P4kxMsiPhase $Diagnostics $phase -RequiredCleanup

    $tracePhase = $null
    if ($Diagnostics.sync_trace -and $Diagnostics.active.Count) {
        $scope = $Diagnostics.active[$Diagnostics.active.Count-1].phase
        if ($scope -cin @('lifecycle/feature-noop','lifecycle/upgrade')) { $tracePhase = $scope.Substring('lifecycle/'.Length) }
    }
    if ($tracePhase) { Send-P4kxMsiSyncMarker $Diagnostics.sync_trace "$tracePhase-client" begin }
    $traceWaitFailure = $null
    $process = $null
    $launchAttempted = $false
    $completed = $false
    $failure = $null
    try {
        $phase = Start-P4kxMsiInvocationPhase $Diagnostics 'start'
        $workerDeadline = if ($null -ne $RawFixture) { $RawFixture.worker_deadline_utc }
        if ($ProductBoundary -and $phase) {
            Wait-P4kxMsiBoundary $ProductBoundary $Diagnostics $workerDeadline
        }
        $clientClock = [Diagnostics.Stopwatch]::StartNew()
        $budget = Get-P4kxMsiClientBudget $workerDeadline
        $launchAttempted = $true
        $process = Start-P4kxMsiProcess $start
        if ($null -eq $process) { throw 'MSI process launch returned no handle.' }
        Stop-P4kxMsiPhase $Diagnostics $phase -RequiredCleanup

        $client = $null
        if ($null -ne $Diagnostics) {
            $started = try { [DateTimeOffset]::new($process.StartTime).ToUnixTimeMilliseconds() }
                       catch [InvalidOperationException], [ComponentModel.Win32Exception] { $null }
            $client = @{pid=[int]$process.Id; started_utc_ms=$started; exit_code=$null}
        }
        $phase = Start-P4kxMsiInvocationPhase $Diagnostics 'wait' $client
        if ($tracePhase) {
            # An owned MSI client must still be supervised when checkpoint delivery fails.
            try { Send-P4kxMsiSyncMarker $Diagnostics.sync_trace "$tracePhase-wait" begin -ClientPid $client.pid }
            catch { $traceWaitFailure = $_.Exception }
        }
        $waitMilliseconds = [int][Math]::Max(0L, $budget.wait_ms - $clientClock.ElapsedMilliseconds)
        if (-not $process.WaitForExit($waitMilliseconds)) {
            if ($null -ne $RawFixture) { $RawFixture.interrupted = $true }
            $termination = Start-P4kxMsiInvocationPhase $Diagnostics 'terminate'
            try {
                $process.Kill($false)
                $cleanupRemaining = $budget.wait_ms + $budget.cleanup_ms - $clientClock.ElapsedMilliseconds
                $cleanupMilliseconds = [int][Math]::Clamp($cleanupRemaining, 0L, [long]$budget.cleanup_ms)
                if (-not $process.WaitForExit($cleanupMilliseconds)) { throw 'MSI process did not stop after its deadline.' }
            } catch {
                Stop-P4kxMsiPhase $Diagnostics $termination -Failure $_.Exception -RequiredCleanup
                throw
            }
            Stop-P4kxMsiPhase $Diagnostics $termination -RequiredCleanup
            throw "MSI operation timed out: $Log"
        }
        $completed = $true
        if ($null -ne $client) {
            $client.exit_code = try { $process.ExitCode }
                                catch [InvalidOperationException], [ComponentModel.Win32Exception] { $null }
        }
        Stop-P4kxMsiPhase $Diagnostics $phase -RequiredCleanup
        if ($ProductBoundary -ceq 'upgrade' -and $phase -and $client.exit_code -eq 0) {
            Wait-P4kxMsiBoundary $ProductBoundary $Diagnostics $workerDeadline
        }

        if ($tracePhase) {
            $phase = $null
            if ($traceWaitFailure) { throw $traceWaitFailure }
            Send-P4kxMsiSyncMarker $Diagnostics.sync_trace "$tracePhase-wait" end -ClientPid $client.pid
            Send-P4kxMsiSyncMarker $Diagnostics.sync_trace "$tracePhase-client" end
        }
        $phase = Start-P4kxMsiInvocationPhase $Diagnostics 'post-capture'
        Write-P4kxPathTransition $pathBefore (Get-P4kxUserPathState) "$Log.path.json"
        $rawAfter = if ($null -ne $RawFixture) { Get-P4kxRawMsiImage $RawFixture } else { $null }
        Stop-P4kxMsiPhase $Diagnostics $phase -RequiredCleanup
        $phase = $null
        if ($process.ExitCode -ne $ExpectedCode) {
            if (Test-Path -LiteralPath $Log) {
                $trace = (Get-P4kxMsiBindingTrace $Log) -join ','
                Write-Host "MSI PATH actions [$trace]"
            }
            throw "MSI exited $($process.ExitCode), expected $ExpectedCode ($Log)"
        }
    } catch {
        $failure = $_.Exception
        if ($traceWaitFailure -and ![object]::ReferenceEquals($failure,$traceWaitFailure)) {
            $failure = [AggregateException]::new('MSI client supervision and marker delivery failed.',[Exception[]]@($failure,$traceWaitFailure))
        }
        if ($launchAttempted -and -not $completed -and $null -ne $RawFixture) { $RawFixture.interrupted=$true }
        Stop-P4kxMsiPhase $Diagnostics $phase -Failure $failure -RequiredCleanup
    }
    if ($null -ne $process) {
        try { $process.Dispose() } catch {
            if ($null -ne $failure) { throw [AggregateException]::new('MSI invocation and disposal failed.', [Exception[]]@($failure,$_.Exception)) }
            throw
        }
    }
    if ($null -ne $failure) { throw $failure }
    if ($null -ne $RawFixture) { return @{raw_before=$rawBefore;raw_after=$rawAfter;exit_code=$ExpectedCode} }
}

function Get-P4kxInstalledProducts {
    param([string]$UpgradeCode)
    $installer = New-Object -ComObject WindowsInstaller.Installer
    $related = Get-P4kxComProperty $installer 'RelatedProducts' @("{$($UpgradeCode.Trim('{}'))}")
    $count = Get-P4kxComProperty $related 'Count' @()
    return @(for ($index = 0; $index -lt $count; $index++) { Get-P4kxComProperty $related 'Item' @($index) })
}

function Assert-P4kxInstalledProduct {
    param($Metadata, [string]$Folder, [string]$Shortcut)
    $products = @(Get-P4kxInstalledProducts $Metadata.upgrade)
    if ($products.Count -ne 1 -or $products[0] -ine $Metadata.product) { throw 'MSI registration is not the expected single installation.' }
    $installer = New-Object -ComObject WindowsInstaller.Installer
    $version = Get-P4kxComProperty $installer 'ProductInfo' @($products[0], 'VersionString')
    if ($version -cne $Metadata.version) { throw 'Installed MSI version differs.' }
    if (-not (Test-Path -LiteralPath $Shortcut)) { throw 'Missing Start menu shortcut.' }
    $entries = @([Environment]::GetEnvironmentVariable('Path', 'User') -split ';' | Where-Object { $_ })
    if (@($entries | Where-Object { $_.TrimEnd('\') -ieq $Folder }).Count -ne 1) { throw 'Installed user PATH entry is not unique.' }
    if (-not (Test-Path 'HKCU:\Software\P4KX')) { throw 'Missing installer HKCU identity.' }
}

function Assert-P4kxUninstalled {
    param([string]$UpgradeCode, [string]$Folder, [string]$Shortcut, $OriginalPath)
    Assert-P4kxInstallationOwnershipAbsent $UpgradeCode $Folder $Shortcut
    Assert-P4kxPathRestored $OriginalPath (Get-P4kxUserPathState)
}

function Assert-P4kxInstallationOwnershipAbsent {
    param([string]$UpgradeCode, [string]$Folder, [string]$Shortcut)
    Assert-P4kxMsiRegistrationAbsent $UpgradeCode $Shortcut
    if (Test-Path -LiteralPath $Folder) { throw 'MSI left behind installation ownership.' }
}

function Assert-P4kxMsiRegistrationAbsent {
    param([string]$UpgradeCode, [string]$Shortcut)
    if (@(Get-P4kxInstalledProducts $UpgradeCode).Count -ne 0 -or
        (Test-Path -LiteralPath $Shortcut) -or
        (Test-Path 'HKCU:\Software\P4KX')) { throw 'MSI left behind installation ownership.' }
}

function Assert-P4kxPostExecuteRollback([string]$Log) {
    # RollbackInfo also occurs during forward execution. Require the engine to run our rollback action.
    $end = '^Action ended [0-9:]+: '
    $engine = '^MSI \(s\) \([0-9A-Fa-f]+:[0-9A-Fa-f]+\) \[[0-9:]+\]: Executing op: '
    $evidence = @(
        ($end + 'InstallExecute\. Return value 1\.$'),
        ($end + 'P4kxRollbackProbe\. Return value 3\.$'),
        ($engine + 'CustomActionRollback\(Action=P4kxPathRollback,[^\r\n]*\)$'),
        ($engine + 'CustomActionRollback\(Action=P4kxPathNotifyRollback,[^\r\n]*\)$'),
        ($end + 'INSTALL\. Return value 3\.$')
    )
    $next = 0
    foreach ($line in Get-Content -LiteralPath $Log) {
        if ($line -cmatch $evidence[$next]) {
            $next++
            if ($next -eq $evidence.Count) { return }
        }
    }
    throw 'Failure did not demonstrate post-execute MSI rollback.'
}

function Assert-P4kxLegacyOwnershipAbsent {
    param($Context)
    if ($Context.legacy_keys.Count -eq 0) { return }
    $folder = Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'Programs/P4K-Extractor'
    $shortcut = Join-Path ([Environment]::GetFolderPath('Programs')) 'P4K-Extractor.lnk'
    if ((Test-Path -LiteralPath $folder) -or (Test-Path -LiteralPath $shortcut)) { throw 'Historical installation files remain.' }
    foreach ($key in $Context.legacy_keys) { if (Test-Path -LiteralPath "HKCU:\$key") { throw 'Historical installer identity remains.' } }
}
