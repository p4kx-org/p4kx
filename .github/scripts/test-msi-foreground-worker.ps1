param(
    [string]$Target, [string]$Msi, [string]$NextMsi, [string]$NextVersion, [string]$UpgradeCode,
    [string]$OtherArchitectureMsi, [string]$FixtureDirectory, [string]$OutputDirectory,
    [string]$RegistryFixture, [string]$RegistryFixtureSha256, [string]$HelperExecutable, [string]$PreviousMsi,
    [Parameter(Mandatory)][ValidateSet('Path','Product')][string]$Scenario,
    [switch]$LifecycleWorker, [string]$WorkerLocation, [string]$WorkerProcessDirectory
)
$ErrorActionPreference = 'Stop'
if (-not $LifecycleWorker -or $env:GITHUB_SHA -cne ('f'*40)) { throw 'Expected the harmless worker fixture.' }
. (Join-Path $PSScriptRoot 'msi-diagnostic-runner.ps1')
$directory = Join-Path $OutputDirectory 'diagnostics'
Write-P4kxMsiDiagnosticSources $PSBoundParameters $PSScriptRoot $directory
Write-P4kxMsiDiagnosticInputs $PSBoundParameters $directory
$journal = New-P4kxMsiPhaseContext $directory $Target
$worker = Start-P4kxMsiPhase $journal 'worker'
if ($Scenario -ceq 'Path') {
    Copy-Item -LiteralPath (Join-Path $FixtureDirectory 'expected.json') -Destination (Join-Path $OutputDirectory 'installer.json')
} else {
    New-Item -ItemType Directory -Path (Join-Path $OutputDirectory 'installed') | Out-Null
    '{}' | Set-Content -LiteralPath (Join-Path $OutputDirectory 'installed/runtime.json')
    '{}' | Set-Content -LiteralPath (Join-Path $OutputDirectory 'installer.json')
}
$cleanup = Start-P4kxMsiPhase $journal 'final-cleanup'
Stop-P4kxMsiPhase $journal $cleanup
Stop-P4kxMsiPhase $journal $worker
