$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
.github/scripts/test-msi-feedback-workflow.ps1
.github/scripts/test-msi-feedback-budget.ps1
.github/scripts/test-msi-feedback-chain-workflow.ps1
.github/scripts/test-msi-phase-journal-encoding.ps1 -Directory (Join-Path $env:P4KX_PACKAGE_TASK 'contracts/msi-phase-journal-encoding')
.github/scripts/test-msi-feedback-parent.ps1 -Directory (Join-Path $env:P4KX_PACKAGE_TASK 'contracts/msi-feedback-parent')
.github/scripts/test-msi-snapshot-console.ps1 -Directory (Join-Path $env:P4KX_PACKAGE_TASK 'contracts/msi-snapshot-console')
.github/scripts/test-msi-snapshot-delay.ps1 -Directory (Join-Path $env:P4KX_PACKAGE_TASK 'contracts/msi-snapshot-delay')
.github/scripts/test-msi-snapshot-budget.ps1 -Directory (Join-Path $env:P4KX_PACKAGE_TASK 'contracts/msi-snapshot-budget')
foreach ($case in @('Complete','Timeout','Admission')) {
  .github/scripts/test-msi-observer.ps1 -Directory (Join-Path $env:P4KX_PACKAGE_TASK ('contracts/msi-observer-'+$case.ToLowerInvariant())) -Case $case -Milliseconds 10000 -SnapshotWaitMilliseconds 250 -DetachedFinish
}
.github/scripts/test-msi-diagnostics.ps1 -Directory (Join-Path $env:P4KX_PACKAGE_TASK 'contracts/msi-diagnostics')
.github/scripts/test-msi-diagnostic-failures.ps1 -Directory (Join-Path $env:P4KX_PACKAGE_TASK 'contracts/msi-diagnostic-failures')
.github/scripts/test-msi-raw-fixture.ps1
.github/scripts/test-msi-path-verification.ps1
