param([Parameter(Mandatory)][string]$Directory, [switch]$PublisherFixture)
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'msi-sync-trace.ps1')
. (Join-Path $PSScriptRoot 'msi-diagnostic-budget.ps1')

if ($PublisherFixture) {
    $trace=New-P4kxMsiSyncTrace $Directory (Join-Path $Directory 'fixture-sources') $env:P4KX_TARGET
    $tokens=$null; $errors=$null
    $source=[Management.Automation.Language.Parser]::ParseFile((Join-Path $PSScriptRoot 'check-msi.ps1'),[ref]$tokens,[ref]$errors)
    if ($errors.Count) { throw 'Cannot parse the native lifecycle for the publisher fixture.' }
    $checks=$source.FindAll({param($node) $node -is [Management.Automation.Language.CommandAst] -and
        $node.GetCommandName() -ceq 'Invoke-TrackedLifecycleCheck'},$true)
    foreach ($check in $checks) {
        $phase=$check.CommandElements[1].Value
        Invoke-P4kxMsiSyncOperation $trace $phase {
            if ($phase -cin @('feature-noop','upgrade')) {
                Send-P4kxMsiSyncMarker $trace "$phase-client" begin
                Send-P4kxMsiSyncMarker $trace "$phase-wait" begin -ClientPid 101
                Send-P4kxMsiSyncMarker $trace "$phase-wait" end -ClientPid 101
                Send-P4kxMsiSyncMarker $trace "$phase-client" end
            }
        }
    }
    return
}

function New-TestTrace([string]$Name) {
    $path = (New-Item -ItemType Directory -Path (Join-Path $Directory $Name)).FullName
    return @{directory=$path;target='aarch64-pc-windows-msvc';sequence=0;failed=$false;binding=@{msi_sha256=('a'*64)}}
}

function Start-TestPublisher($Trace,[switch]$WrongDigest) {
    $job = Start-ThreadJob -ArgumentList $Trace.directory,([bool]$WrongDigest) -ScriptBlock {
        param($directory,$wrong)
        Set-Content -LiteralPath (Join-Path $directory 'ready') -Value 'ready'
        foreach ($number in 1,2) {
            $stem=Join-Path $directory ('{0:d2}' -f $number)
            $clock=[Diagnostics.Stopwatch]::StartNew()
            while (![IO.File]::Exists("$stem.request.json") -and $clock.ElapsedMilliseconds -lt 5000) { Start-Sleep -Milliseconds 10 }
            if (![IO.File]::Exists("$stem.request.json")) { throw 'Worker did not request its marker.' }
            $digest=(Get-FileHash -LiteralPath "$stem.request.json").Hash.ToLowerInvariant()
            if ($number -eq 1) {
                Start-Sleep -Milliseconds 100
                if ([IO.File]::Exists((Join-Path $directory 'executed'))) { throw 'The operation preceded remote confirmation.' }
            }
            $ack=@{role='native-msi-sync-ack'; sequence=$number; request_sha256=$digest; artifact_digest=$digest; artifact_id='123'}
            if ($wrong) { $ack.request_sha256='0'*64 }
            $ack | ConvertTo-Json -Compress | Set-Content -LiteralPath "$stem.tmpack" -Encoding utf8NoBOM
            [IO.File]::Move("$stem.tmpack","$stem.ack.json")
            if ($wrong) { return }
        }
    }
    $timer=[Diagnostics.Stopwatch]::StartNew()
    while (!(Test-Path -LiteralPath (Join-Path $Trace.directory 'ready')) -and $timer.ElapsedMilliseconds -lt 5000) { Start-Sleep -Milliseconds 10 }
    if ($timer.ElapsedMilliseconds -ge 5000) { throw 'Test publisher failed to start.' }
    return $job
}

function Stop-TestPublisher($Job) {
    try {
        if (!(Wait-Job -Job $Job -Timeout 7)) { throw 'Test publisher did not finish.' }
        Receive-Job -Job $Job -ErrorAction Stop
    } finally { Remove-Job -Job $Job -Force }
}

function Assert-RefusedBeforeExecution($Trace,[string]$Reason) {
    $errorText=$null
    try { Invoke-P4kxMsiSyncOperation $Trace 'installed-registry' { Set-Content -LiteralPath (Join-Path $Trace.directory 'executed') -Value 'ran' } }
    catch { $errorText=$_.Exception.Message }
    if ($errorText -notlike "*$Reason*" -or !$Trace.failed -or (Test-Path -LiteralPath (Join-Path $Trace.directory 'executed'))) {
        throw "Unconfirmed native work was admitted or the failure lacks its reason ($errorText)."
    }
}

function Test-WorkerBinding {
    param([string]$Root)
    $diagnostics=(New-Item -ItemType Directory -Path (Join-Path $Root 'fixture-sources')).FullName
    $identity=@{revision=$env:GITHUB_SHA;run=$env:GITHUB_RUN_ID;attempt=$env:GITHUB_RUN_ATTEMPT;target='aarch64-pc-windows-msvc'}
    $admission=$identity+@{leg='synchronous';manifests=@{'aarch64-pc-windows-msvc'=('a'*64)}}
    $inputs=$identity+@{role='native-msi-diagnostic-inputs';inputs=@(@{role='Msi';sha256=('b'*64)},@{role='RegistryFixture';sha256=('c'*64)})}
    $sources=$identity+@{role='native-msi-diagnostic-sources';sources=@(@{name='check-msi.ps1';sha256=('d'*64)})}
    $admission | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath (Join-Path $Root 'comparison-inputs.json')
    $inputs | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath (Join-Path $diagnostics 'diagnostic-inputs.json')
    $sources | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath (Join-Path $diagnostics 'diagnostic-sources.json')
    $state=New-P4kxMsiSyncTrace $Root $diagnostics $identity.target
    if ($state.binding.msi_sha256 -cne ('b'*64) -or $state.binding.registry_fixture_sha256 -cne ('c'*64) -or
        $state.binding.worker_sha256 -cne ('d'*64) -or $state.binding.inventory_sha256 -cne ('a'*64)) {
        throw 'PowerShell marker lost its source or binary identity.'
    }
}
$previous=$env:P4KX_MSI_WORKER_DEADLINE_UTC
try {
    [void](New-Item -ItemType Directory -Path $Directory)
    $env:P4KX_MSI_WORKER_DEADLINE_UTC=[DateTimeOffset]::UtcNow.AddMinutes(2).ToString('o')
    Test-WorkerBinding $Directory
    $trace=New-TestTrace 'confirmed'
    $job=Start-TestPublisher $trace
    $value=Invoke-P4kxMsiSyncOperation $trace 'installed-registry' {
        if (!(Test-Path -LiteralPath (Join-Path $trace.directory '01.ack.json'))) { throw 'Operation ran before acknowledgement.' }
        Set-Content -LiteralPath (Join-Path $trace.directory 'executed') -Value 'ran'
        return 'original result'
    }
    Stop-TestPublisher $job
    $done=Get-Content -LiteralPath (Join-Path $trace.directory '02.request.json') -Raw | ConvertFrom-Json
    if ($value -cne 'original result' -or $done.status -cne 'end') { throw 'Confirmed operation did not retain its result and end marker.' }
    $wrong=New-TestTrace 'wrong'
    $job=Start-TestPublisher $wrong -WrongDigest
    Assert-RefusedBeforeExecution $wrong 'differs'
    Stop-TestPublisher $job
    $missing=New-TestTrace 'missing'
    $env:P4KX_MSI_WORKER_DEADLINE_UTC=[DateTimeOffset]::UtcNow.AddMilliseconds(450).ToString('o')
    $clock=[Diagnostics.Stopwatch]::StartNew()
    Assert-RefusedBeforeExecution $missing 'timed out'
    if ($clock.ElapsedMilliseconds -gt 3000) { throw 'The missing acknowledgement exceeded the original worker allowance.' }
} finally { $env:P4KX_MSI_WORKER_DEADLINE_UTC=$previous }
