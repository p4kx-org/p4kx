$ErrorActionPreference = 'Stop'
$workflows = Join-Path $PSScriptRoot '../workflows'
$entry = Get-Content -Raw -LiteralPath (Join-Path $workflows 'release-windows.yml')
$native = Get-Content -Raw -LiteralPath (Join-Path $workflows 'release-windows-native.yml')
$manual = Get-Content -Raw -LiteralPath (Join-Path $workflows 'release-windows-execute.yml')

function Assert-Ordered([string]$Text, [string[]]$Required) {
    $offset = 0
    foreach ($marker in $Required) {
        $index = $Text.IndexOf($marker, $offset, [StringComparison]::Ordinal)
        if ($index -lt 0) { throw "Missing or misplaced Windows workflow requirement '$marker'." }
        $offset = $index + $marker.Length
    }
}

Assert-Ordered $entry @(
    '  verify:', 'needs: build', "needs.build.result == 'success' && !inputs.windows-msi-comparison && !inputs.windows-msi-deferred-finish",
    'fail-fast: false', 'fromJSON(inputs.matrix)', 'uses: ./.github/workflows/release-windows-native.yml',
    'target: ${{ matrix.target }}', 'runner: ${{ matrix.runner }}',
    '  deferred:', '&& inputs.windows-msi-deferred-finish && !inputs.windows-msi-comparison',
    'uses: ./.github/workflows/release-windows-execute.yml'
)
if ($manual.Contains('name: release-') -or $native -match 'invoke-msi-observer|msi-finish-relay|msi-sync-trace|P4KX_MSI_SYNC_TRACE|gh release download|cargo build') {
    throw 'Release execution and manual diagnostics must stay separate.'
}
if ([regex]::Matches($native, 'runs-on: \$\{\{ inputs.runner \}\}').Count -ne 3) { throw 'Each check needs its own native runner.' }
if ([regex]::Matches($native, 'continue-on-error:').Count -ne 1) { throw 'Only the first bundle download has a retry.' }
Assert-Ordered $native @(
    '  controls:', 'windows-package-controls.ps1', 'test-msi-foreground.ps1',
    '  portable:', 'receipt: ${{ steps.receipt.outputs.artifact-id }}',
    '- &download', 'continue-on-error: true', 'pattern: windows-build-*-pc-windows-msvc', 'digest-mismatch: error',
    '- &retry', "steps.windows-input-download.outcome == 'failure'", 'pattern: windows-build-*-pc-windows-msvc', 'digest-mismatch: error',
    '- &select', 'steps.windows-input-download.outputs.download-path || steps.windows-input-retry.outputs.download-path',
    '- &admit', 'Confirm-P4kxWindowsPackageInputs', '-ValidateArchive -PackagedRuntime',
    'windows-portable-smoke.ps1', 'New-P4kxWindowsPortableProof', '- id: receipt', 'if-no-files-found: error',
    '  installer:', 'needs: portable', '- *checkout', '- *task', '- *download', '- *retry', '- *select', '- *admit',
    'artifact-ids: ${{ needs.portable.outputs.receipt }}', 'merge-multiple: true', 'digest-mismatch: error',
    'read-windows-portable.ps1', 'prepare-windows-installer.ps1', 'name: windows-msi-ready-', 'if-no-files-found: error',
    'prepare-msi-feedback.ps1', 'id: lifecycle', 'fromJSON(steps.budget.outputs.minutes)', 'msi-foreground.ps1 -Invocation',
    'id: evidence', 'if: always()', 'name: windows-msi-foreground-', '/installer-check/**/*.json', '/installer-check/**/*.jsonl',
    'if-no-files-found: error', "success() && steps.lifecycle.outcome == 'success' && steps.evidence.outcome == 'success'",
    'id: record', 'steps.lifecycle.outputs.proof_sha256', '-ExpectedProofSha256 $env:MSI_PROOF_SHA256', 'read-windows-portable.ps1',
    'record-windows-release-runtime.ps1', '-PortableResult $portable -InstallerProofSha256 $env:MSI_PROOF_SHA256', "success() && steps.record.outcome == 'success'",
    'name: release-${{ inputs.target }}', 'if-no-files-found: error'
)
'PASS: independent native controls, immutable portable handoff, foreground lifecycle and mandatory terminal evidence.'
