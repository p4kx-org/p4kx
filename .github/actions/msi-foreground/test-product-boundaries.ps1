# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

param([string]$Directory)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot '../../scripts/msi-installation.ps1')

function Wait-TestFile([string]$Pattern) {
    $deadline = [DateTimeOffset]::UtcNow.AddSeconds(20)
    while (!(Test-Path $Pattern)) {
        if ([DateTimeOffset]::UtcNow -ge $deadline) { throw "Missing test file $Pattern" }
        Start-Sleep -Milliseconds 50
    }
}

function Assert-P4kxMsiMutationReady { }
function New-P4kxMsiexecStartInfo { return 'mock-only' }
function Get-P4kxUserPathState { return @{} }
function Write-P4kxPathTransition { }
function Get-P4kxRawMsiImage {
    param($Fixture)
    if ($env:TEST_UPLOAD -eq 'limited') {
        $Fixture.worker_deadline_utc = [DateTimeOffset]::UtcNow.AddSeconds(318).ToString('o')
    }
    return @{}
}
function Start-P4kxMsiProcess {
    param($StartInfo)
    if ($StartInfo -ne 'mock-only') { throw 'Unexpected process input' }
    $decision = Join-Path $Directory "product-boundary-$($context.sequence).json"
    if ((Test-Path $decision) -ne ($name -ne 'uninstall')) { throw 'Wrong decision at client launch' }
    $client = [pscustomobject]@{ Id = 123; StartTime = [datetime]::Now; ExitCode = 0 }
    $client | Add-Member ScriptMethod WaitForExit { return $true }
    $client | Add-Member ScriptMethod Dispose { }
    return $client
}

$context = New-P4kxMsiPhaseContext $Directory $env:P4KX_TARGET
$worker = Start-P4kxMsiPhase $context worker
if ($env:TEST_UPLOAD -eq 'busy') { Wait-TestFile 'finish-relay/windows-msi-progress-*-001/ack' }
if ($env:TEST_UPLOAD -eq 'offline') { $env:P4KX_MSI_BOUNDARIES = '0' }
$names = if ($env:TEST_UPLOAD -eq 'ok') {
    Get-P4kxMsiBoundaryNames $context.target
} elseif ($env:TEST_UPLOAD -in 'limited','offline','late-exit') { 'upgrade' } else { 'rollback' }
foreach ($name in (@($names) + 'uninstall')) {
    $phase = Start-P4kxMsiPhase $context "lifecycle/$name"
    $fixture = @{worker_deadline_utc = [DateTimeOffset]::UtcNow.AddMinutes(10).ToString('o')}
    $result = Invoke-P4kxMsiexec @() 'mock.log' -RawFixture $fixture -Diagnostics $context -ProductBoundary $name
    if ($result.exit_code -ne 0) { throw 'Unexpected MSI result' }
    Stop-P4kxMsiPhase $context $phase
    if ($name -in 'rollback','upgrade') { 'done' | Set-Content advanced }
}
Stop-P4kxMsiPhase $context $worker
if ($context.failures.Count) { throw $context.failures[0] }
if ($env:TEST_UPLOAD -eq 'busy') { Wait-TestFile 'finish-relay/windows-msi-progress-*-002/ack' }
if ($env:TEST_UPLOAD -eq 'late') { Wait-TestFile 'finish-relay/product-signals/5.sent-*' }
if ($env:TEST_UPLOAD -eq 'late-exit') { Wait-TestFile 'finish-relay/product-signals/8.sent-*' }
'done' | Set-Content cleanup
if ($env:TEST_EXIT -ne '0') { exit ([int]$env:TEST_EXIT) }
'proof_sha256=from-original-process' >> $env:GITHUB_OUTPUT
