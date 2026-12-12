param([Parameter(Mandatory)][string]$Directory, [switch]$PathHandoff)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'msi-foreground-evidence.ps1')
if (-not $IsWindows) { throw 'Synthetic foreground checks require native Windows PowerShell.' }

function Assert-Refused([scriptblock]$Action,[string]$Reason) {
    try { & $Action | Out-Null } catch {
        if ($_.Exception.Message -notmatch $Reason) { throw }
        return
    }
    throw "Accepted invalid foreground evidence, expected $Reason."
}

function Test-ChangedRecord([string]$Name,[scriptblock]$Change,[string]$Reason) {
    $path = Join-Path $output $Name
    $saved = [IO.File]::ReadAllBytes($path)
    try {
        $record = Read-P4kxForegroundRecord $path
        & $Change $record
        $record | ConvertTo-Json -Depth 12 | Set-Content -LiteralPath $path -Encoding utf8NoBOM
        Assert-Refused { & $entry -Invocation $invocation -ExpectedProofSha256 $digest } $Reason
    } finally { [IO.File]::WriteAllBytes($path,$saved) }
}

function Test-CommandExitEvidence([string]$Directory) {
    $request = @{mode='Lifecycle'; target=$env:P4KX_TARGET}
    foreach ($failed in 'none','cli/version','mcp/help') {
        $snapshot = Join-Path $Directory $failed
        $null = New-Item -ItemType Directory -Path $snapshot -Force
        $context = New-P4kxMsiPhaseContext $snapshot $request.target
        $worker = Start-P4kxMsiPhase $context 'worker'
        $exits = @{'msiexec/wait'=1603}
        foreach ($command in 'cli/version','mcp/help') {
            $exits["runtime/installed/$command/process-wait"] = if ($failed -ceq $command) { 1 } else { 0 }
        }
        foreach ($phase in $exits.Keys) {
            $client = @{pid=$PID; started_utc_ms=[DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds(); exit_code=$null}
            $wait = Start-P4kxMsiPhase $context $phase -NativeClient $client
            $client.exit_code = $exits[$phase]
            Stop-P4kxMsiPhase $context $wait
        }
        $cleanup = Start-P4kxMsiPhase $context 'final-cleanup'
        Stop-P4kxMsiPhase $context $cleanup
        Stop-P4kxMsiPhase $context $worker
        $result = @{journal=Read-P4kxMsiPhaseJournal $context.journal}
        if ($failed -ceq 'none') {
            Assert-P4kxMsiClosedJournal $request $result $snapshot
        } else {
            Assert-Refused { Assert-P4kxMsiClosedJournal $request $result $snapshot } "$failed/process-wait exited with 1"
        }
    }
}

function Test-ConsoleBackpressure {
    $original = [Console]::Out
    $capture = [IO.StringWriter]::new()
    $state = @{}
    $forward = New-P4kxForegroundProgress $state
    $event = @{schema=1; sequence=1; id=1; parent=0; phase='worker'; status='begin'; utc_ms=1
        elapsed_ms=0; target='x86_64-pc-windows-msvc'; process_arch='X64'}
    $line = '[P4KX-MSI-PHASE]' + ($event | ConvertTo-Json -Compress) + [char]10
    try {
        [Console]::SetOut($capture)
        $sink = [Console]::Out
        [Threading.Monitor]::Enter($sink)
        try {
            & $forward stdout ('unrelated output' + [char]10 + $line)
            $pending = $state.pending
            & $forward stdout ($line.Replace('"sequence":1','"sequence":2'))
            if ($pending.IsCompleted -or $state.pending -ne $pending) { throw 'A blocked console stalled or accumulated progress writes.' }
        } finally { [Threading.Monitor]::Exit($sink) }
        if (-not $pending.Wait(5000) -or $capture.ToString().Trim() -cne '[P4KX-MSI] seq=1 phase=worker status=begin elapsed_ms=0') {
            throw 'Foreground progress did not isolate validated fields from worker output.'
        }
    } finally {
        [Console]::SetOut($original)
        $capture.Dispose()
    }
}

function Test-LatePortalReturn([string]$Directory) {
    function New-P4kxMsiWorkerWindow {
        @{budget_ms=1000; deadline_utc=[DateTimeOffset]::UtcNow.AddSeconds(1).ToString('o')}
    }
    function Invoke-P4kxPortalProcess {
        param($Executable,$Arguments,$Directory,$Name,$Environment,$DeadlineUtc)
        if ($DeadlineUtc -ne (ConvertFrom-P4kxMsiBudgetTimestamp $Environment.P4KX_MSI_WORKER_DEADLINE_UTC)) {
            throw 'Portal did not receive the original absolute worker deadline.'
        }
        Start-Sleep -Milliseconds 1050
        return @{exit_code=0}
    }
    $late = @{Target=$env:P4KX_TARGET; OutputDirectory=$Directory}
    Assert-Refused { Invoke-P4kxMsiDiagnosticWorker (Join-Path $scripts 'check-msi.ps1') $late } 'returned after its original deadline'
    $result = Read-P4kxForegroundRecord (Join-Path $Directory 'diagnostics/diagnostic-result.json')
    if ($result.completed_success -or -not $result.native_completion_unproven) { throw 'Late return acquired lifecycle authority.' }
}

$root = [IO.Path]::GetFullPath($Directory)
if (Test-Path -LiteralPath $root) { throw 'Synthetic foreground directory must be fresh.' }
$scripts = Join-Path $root '.github/scripts'
$config = Join-Path $root '.config'
$output = Join-Path $root 'installer-check'
$feedback = Join-Path $output 'feedback'
$fixture = Join-Path $root 'fixture'
New-Item -ItemType Directory -Path $scripts,$config,$feedback,$fixture -Force | Out-Null
Copy-Item -LiteralPath (Join-Path $PSScriptRoot '../../.config/platforms.json') -Destination $config
foreach ($source in @(Get-P4kxMsiDiagnosticSources $PSScriptRoot)) {
    if ($source.name -cne 'check-msi.ps1') { Copy-Item -LiteralPath (Join-Path $PSScriptRoot $source.name) -Destination $scripts }
}
foreach ($name in @('platform-contract.ps1','msi-foreground.ps1','msi-foreground-evidence.ps1','msi-path-handoff.ps1','msi-path.ps1','binary-machine.ps1','macho-image.ps1')) {
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot $name) -Destination $scripts
}
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'test-msi-foreground-worker.ps1') -Destination (Join-Path $scripts 'check-msi.ps1')
. (Join-Path $scripts 'msi-foreground-evidence.ps1')
$ambiguous = Join-Path $root 'ambiguous.json'
foreach ($json in @(
    '{"completed_success":false,"completed_success":true}',
    '{"worker":{"exit_code":1,"exit\u005fcode":0}}',
    '{"events":[{"status":"error","status":"end"}]}'
)) {
    [IO.File]::WriteAllText($ambiguous, $json)
    Assert-Refused { Read-P4kxForegroundRecord $ambiguous } 'Invalid or duplicate JSON'
    Assert-Refused { Read-P4kxEvidenceObject $ambiguous } 'Invalid or duplicate JSON'
}
$row = Get-P4kxCurrentPlatform
$entry = Join-Path $scripts 'msi-foreground.ps1'
$invocation = Join-Path $root 'msi-invocation.json'
$now = [DateTimeOffset]::UtcNow
$environment = @{
    GITHUB_ACTIONS='true'; RUNNER_ENVIRONMENT='github-hosted'; GITHUB_SHA=('f'*40)
    GITHUB_RUN_ID='1'; GITHUB_RUN_ATTEMPT='2'; GITHUB_OUTPUT=Join-Path $root 'outputs'
    P4KX_TARGET=$row.target; P4KX_MSI_DIAGNOSTIC_DEADLINE_UTC=$now.AddMinutes(15).ToString('o')
    P4KX_MSI_STEP_MINUTES='12'; P4KX_MSI_STEP_COMPUTED_AT_UTC=$now.ToString('o')
    MSI_COMPARISON_LEG=$null; P4KX_MSI_SYNC_TRACE=$null
}
$original = @{}
try {
    foreach ($key in $environment.Keys) {
        $original[$key] = [Environment]::GetEnvironmentVariable($key)
        [Environment]::SetEnvironmentVariable($key,$environment[$key])
    }
    $parameters = @{Scenario='Product'; Target=$row.target; NextVersion='1'; UpgradeCode='test'; FixtureDirectory=$fixture; OutputDirectory=$output}
    $roles = @('Msi','NextMsi','OtherArchitectureMsi','RegistryFixture','HelperExecutable')
    if ($row.arch -ceq 'amd64') { $roles += 'PreviousMsi' }
    foreach ($role in $roles) {
        $parameters[$role] = Join-Path $root $role
        $role | Set-Content -LiteralPath $parameters[$role] -Encoding utf8NoBOM
    }
    'fixture' | Set-Content -LiteralPath (Join-Path $fixture 'sample')
    $parameters.RegistryFixtureSha256 = Get-P4kxForegroundDigest $parameters.RegistryFixture
    if ($PathHandoff) {
        $parameters.Scenario = 'Path'
        $report = & (Join-Path $PSScriptRoot 'test-msi-path-verification.ps1') -Split -FixtureTarget $row.target -FixtureRevision $env:GITHUB_SHA -FixtureRunId $env:GITHUB_RUN_ID -FixtureAttempt $env:GITHUB_RUN_ATTEMPT -FixtureMsiSha256 (Get-P4kxForegroundDigest $parameters.Msi)
        $report.path.fixture_sha256 = $parameters.RegistryFixtureSha256
        $report.path.helper_sha256 = Get-P4kxForegroundDigest $parameters.HelperExecutable
        @{target=$row.target; scenario='Path'; profile_preserved=$true; path_contract=$report.path} |
            ConvertTo-Json -Depth 24 | Set-Content -LiteralPath (Join-Path $fixture 'expected.json')
    }
    $parameters | ConvertTo-Json | Set-Content -LiteralPath $invocation -Encoding utf8NoBOM
    Write-P4kxMsiDiagnosticSources $parameters $scripts $feedback
    Write-P4kxMsiDiagnosticInputs $parameters $feedback
    $env:P4KX_MSI_SYNC_TRACE = 'true'
    Assert-Refused { & $entry -Invocation $invocation } 'Manual comparison'
    $env:P4KX_MSI_SYNC_TRACE = $null
    & $entry -Invocation $invocation
    $line = Get-Content -LiteralPath $env:GITHUB_OUTPUT
    if ($line -cnotmatch '^proof_sha256=([a-f0-9]{64})$') { throw 'Missing original proof output.' }
    $digest = $Matches[1]
    $proof = & $entry -Invocation $invocation -ExpectedProofSha256 $digest
    if (-not $proof.completed_success -or $proof.events -ne 4 -or $proof.parent_pid -ne $PID -or $proof.worker_pid -eq $PID) {
        throw 'Harmless foreground worker did not produce independent process and cleanup proof.'
    }
    if ($PathHandoff) {
        . (Join-Path $scripts 'msi-path-handoff.ps1')
        $receipt = New-Item -ItemType Directory -Path (Join-Path $root 'receipt')
        $portable = Join-Path $receipt 'portable-proof.json'
        '{}' | Set-Content -LiteralPath $portable
        $params = $parameters.Clone()
        $params.Scenario = 'Product'
        $params.OutputDirectory = Join-Path $root 'separate-host'
        $params.Msi = Join-Path $root 'product.msi'
        Copy-Item -LiteralPath $parameters.Msi -Destination $params.Msi
        $current = Join-Path $root 'product.json'
        $params | ConvertTo-Json | Set-Content -LiteralPath $current
        $env:GITHUB_RUN_ATTEMPT = '3'
        $env:P4KX_MSI_DIAGNOSTIC_DEADLINE_UTC = $now.AddMinutes(30).ToString('o')
        $part = Read-P4kxPathHandoff $root $digest $current $portable
        if ($part.scenario -cne 'Path' -or $part.attempt -cne '2') { throw 'Original PATH attempt lost.' }
        Assert-Refused { Read-P4kxPathHandoff $root ('0'*64) $current $portable } 'digest'
        Assert-Refused { Read-P4kxPathHandoff $root $digest $current $current } 'different portable'
        Assert-Refused { Read-P4kxPathHandoff $root $digest $invocation $portable } 'roles'
        $env:GITHUB_RUN_ATTEMPT = '1'
        Assert-Refused { Read-P4kxPathHandoff $root $digest $current $portable } 'attempt'
        $env:GITHUB_RUN_ATTEMPT = '3'
        'changed' | Set-Content -LiteralPath $params.Msi
        Assert-Refused { Read-P4kxPathHandoff $root $digest $current $portable } 'digest'
        Copy-Item -LiteralPath $parameters.Msi -Destination $params.Msi -Force
        '{}' | Set-Content -LiteralPath (Join-Path $output 'installer.json')
        Assert-Refused { Read-P4kxPathHandoff $root $digest $current $portable } 'evidence differs'
        Write-Host 'PASS independent PATH handoff, earlier attempts, role, package and proof rejection.'
        return
    }
    Assert-Refused { & $entry -Invocation $invocation } 'requires fresh'
    Assert-Refused { & $entry -Invocation $invocation -ExpectedProofSha256 ('0'*64) } 'proof digest'
    Assert-Refused { Get-P4kxForegroundProof $invocation $parameters $PID $proof.began_utc $now.AddHours(1).ToString('o') } 'allowance'
    $start = 'diagnostics/diagnostic-start.json'
    $result = 'diagnostics/diagnostic-result.json'
    $wrapped = Join-Path $root 'wrapped.json'
    '[{"schema":1}]' | Set-Content -LiteralPath $wrapped
    Assert-Refused { Read-P4kxForegroundRecord $wrapped } 'Expected a foreground MSI record'
    Test-ChangedRecord $start { param($r) $r.schema='1' } 'receipt'
    Test-ChangedRecord $start { param($r) $r.attempt=@() } 'attempt'
    Test-ChangedRecord $start { param($r) $r.parent_pid++ } 'worker result'
    Test-ChangedRecord $start { param($r) $r.role='native-msi-admission-start' } 'receipt'
    Test-ChangedRecord $start { param($r) $r.process_arch='wrong' } 'host'
    Test-ChangedRecord $start { param($r) $r.attempt='3' } 'attempt'
    Test-ChangedRecord $result { param($r) $r.completed_success=@() } 'result.completed_success'
    Test-ChangedRecord $result { param($r) $r.worker.exit_code=$false } 'worker result'
    Test-ChangedRecord $result { param($r) $r.worker.exited=1 } 'worker.exited'
    Test-ChangedRecord $result { param($r) $r.worker.Remove('timed_out') } 'worker.timed_out'
    Test-ChangedRecord $result { param($r) $r.journal.events=@() } 'journal'
    Test-ChangedRecord $result { param($r) $r.worker.exit_code=1 } 'worker result'
    Test-ChangedRecord $result { param($r) $r.worker.exited=$false } 'worker result'
    Test-ChangedRecord $result { param($r) $r.worker.timed_out=$true } 'worker.timed_out'
    Test-ChangedRecord $result { param($r) $r.worker_result_returned=$false } 'worker result'
    Test-ChangedRecord $result { param($r) $r.budget_ms=600001 } 'worker result'
    Test-ChangedRecord $result { param($r) $r.revision='stale' } 'revision'
    Test-ChangedRecord 'diagnostics/diagnostic-inputs.json' { param($r) $r.inputs[0]=$r.inputs[1] } 'duplicate'
    Test-ChangedRecord 'feedback/diagnostic-sources.json' { param($r) $r.sources[0].sha256='stale' } 'digest'
    Test-ChangedRecord 'feedback/diagnostic-sources.json' { param($r) $r.sources[0].sha256=@() } 'digest'
    Test-ChangedRecord 'installer.json' { param($r) $r.other=1 } 'evidence changed'
    $journal = Join-Path $output 'diagnostics/phase-journal.jsonl'
    $saved = [IO.File]::ReadAllText($journal)
    try {
        [IO.File]::WriteAllText($journal,$saved.Replace('final-cleanup','other'))
        Assert-Refused { & $entry -Invocation $invocation -ExpectedProofSha256 $digest } 'cleanup'
        $lines = $saved.TrimEnd().Split([char]10)
        $lines[2] = $lines[2].Replace('"status":"end"','"status":"error"')
        [IO.File]::WriteAllText($journal,($lines -join [char]10)+[char]10)
        Assert-Refused { & $entry -Invocation $invocation -ExpectedProofSha256 $digest } 'cleanup'
        [IO.File]::WriteAllText($journal,$saved.TrimEnd())
        Assert-Refused { & $entry -Invocation $invocation -ExpectedProofSha256 $digest } 'journal'
    } finally { [IO.File]::WriteAllText($journal,$saved) }
    Test-CommandExitEvidence (Join-Path $root 'commands')
    Test-ConsoleBackpressure
    Test-LatePortalReturn (Join-Path $root 'late')
    'changed' | Set-Content -LiteralPath $parameters.Msi
    Assert-Refused { & $entry -Invocation $invocation -ExpectedProofSha256 $digest } 'digest'
    Write-Host 'PASS native foreground supervision, cleanup, original deadlines, source and staged input binding with a harmless worker.'
} finally {
    foreach ($key in $original.Keys) { [Environment]::SetEnvironmentVariable($key,$original[$key]) }
}
