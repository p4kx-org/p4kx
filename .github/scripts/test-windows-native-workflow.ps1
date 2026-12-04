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
if ($manual.Contains('name: release-') -or $native -match 'invoke-msi-observer|uses: \./\.github/actions/msi-finish-relay|msi-sync-trace|P4KX_MSI_SYNC_TRACE|gh release download|cargo build') {
    throw 'Release execution and manual diagnostics must stay separate.'
}
if ([regex]::Matches($native, 'runs-on: \$\{\{ inputs.runner \}\}').Count -ne 4) { throw 'Each check needs its own native runner.' }
if ([regex]::Matches($native, 'continue-on-error:').Count -ne 1) { throw 'Only the first bundle download has a retry.' }
Assert-Ordered $native @(
    '  controls:', 'windows-package-controls.ps1', 'test-msi-foreground.ps1', 'test-msi-foreground.ps1 -PathHandoff', 'node --test .github/actions/msi-foreground/foreground.test.mjs',
    '  portable:', 'receipt: ${{ steps.receipt.outputs.artifact-id }}',
    '- &download', 'continue-on-error: true', 'pattern: windows-build-*-pc-windows-msvc', 'digest-mismatch: error',
    '- &retry', "steps.windows-input-download.outcome == 'failure'", 'pattern: windows-build-*-pc-windows-msvc', 'digest-mismatch: error',
    '- &select', 'steps.windows-input-download.outputs.download-path || steps.windows-input-retry.outputs.download-path',
    '- &admit', 'Confirm-P4kxWindowsPackageInputs', '-ValidateArchive -PackagedRuntime',
    'windows-portable-smoke.ps1', 'New-P4kxWindowsPortableProof', '- id: receipt', 'if-no-files-found: error',
    '  path:', 'name: MSI Path (${{ inputs.target }})', 'needs: portable', 'P4KX_MSI_SCENARIO: Path',
    'proof_sha256: ${{ steps.verified.outputs.proof_sha256 }}', 'artifact_id: ${{ steps.verified.outputs.artifact_id }}',
    '- &reserve', '- *checkout', '- *task', '- *download', '- *retry', '- *select', '- *admit',
    '- &require-portable', '- &fetch-portable', 'artifact-ids: ${{ needs.portable.outputs.receipt }}', 'merge-multiple: true', 'digest-mismatch: error',
    '- &prepare-msi', 'read-windows-portable.ps1', 'prepare-windows-installer.ps1 -Scenario $env:P4KX_MSI_SCENARIO',
    '.github/scripts/write-msi-runner-host.ps1 -Directory (Join-Path $env:P4KX_PACKAGE_TASK ''installer-check/feedback'')',
    '- &stage-client', 'stage-msi-finish-relay.ps1', '- &ready', 'name: windows-msi-ready-${{ github.run_attempt }}-${{ inputs.target }}-${{ env.P4KX_MSI_SCENARIO }}',
    '${{ env.P4KX_PACKAGE_TASK }}/installer-check/feedback/*.json',
    'if-no-files-found: error', '- &budget', 'prepare-msi-feedback.ps1', '- &lifecycle', 'id: lifecycle',
    'fromJSON(steps.budget.outputs.minutes)', 'uses: ./.github/actions/msi-foreground',
    '- &evidence', 'id: evidence', 'if: always()', 'name: windows-msi-foreground-${{ github.run_attempt }}-${{ inputs.target }}-${{ env.P4KX_MSI_SCENARIO }}',
    '/msi-invocation.json', '/installer-check/**/*.json', '/installer-check/**/*.jsonl', '/receipt/portable-proof.json',
    'if-no-files-found: error', '- &verify-msi', "success() && steps.lifecycle.outcome == 'success' && steps.evidence.outcome == 'success'",
    'id: verified', 'MSI_PROOF_SHA256: ${{ steps.lifecycle.outputs.proof_sha256 }}', 'MSI_ARTIFACT_ID: ${{ steps.evidence.outputs.artifact-id }}',
    'msi-foreground.ps1 -Invocation', '-ExpectedProofSha256 $env:MSI_PROOF_SHA256', '$proof.completed_success -ne $true',
    '$proof.scenario -cne $env:P4KX_MSI_SCENARIO', '"proof_sha256=$env:MSI_PROOF_SHA256" >> $env:GITHUB_OUTPUT',
    '"artifact_id=$env:MSI_ARTIFACT_ID" >> $env:GITHUB_OUTPUT',
    '  product:', 'name: MSI Product (${{ inputs.target }})', 'needs: [portable, path]', 'P4KX_MSI_SCENARIO: Product',
    '- *reserve', '- *checkout', '- *task', '- *download', '- *retry', '- *select', '- *admit', '- *require-portable', '- *fetch-portable', '- *prepare-msi',
    'PATH_ARTIFACT_ID: ${{ needs.path.outputs.artifact_id }}', 'PATH_PROOF_SHA256: ${{ needs.path.outputs.proof_sha256 }}',
    '$env:PATH_ARTIFACT_ID -cnotmatch', '$env:PATH_PROOF_SHA256 -cnotmatch',
    'artifact-ids: ${{ needs.path.outputs.artifact_id }}', 'merge-multiple: true', '/path-handoff', 'digest-mismatch: error',
    'PATH_PROOF_SHA256: ${{ needs.path.outputs.proof_sha256 }}', '. .github/scripts/msi-path-handoff.ps1',
    'Read-P4kxPathHandoff -Directory', '-ExpectedDigest $env:PATH_PROOF_SHA256', '-CurrentInvocation', '-PortableProof',
    '- *stage-client', '- *ready', '- *budget', '- *lifecycle', '- *evidence', '- *verify-msi',
    "success() && steps.verified.outcome == 'success'", 'id: record',
    'MSI_PROOF_SHA256: ${{ steps.verified.outputs.proof_sha256 }}', 'PRODUCT_ARTIFACT_ID: ${{ steps.verified.outputs.artifact_id }}',
    'PATH_PROOF_SHA256: ${{ needs.path.outputs.proof_sha256 }}', 'PATH_ARTIFACT_ID: ${{ needs.path.outputs.artifact_id }}',
    'read-windows-portable.ps1', 'record-windows-release-runtime.ps1', '-PortableResult $portable -InstallerProofSha256 $env:MSI_PROOF_SHA256',
    '-PathProofSha256 $env:PATH_PROOF_SHA256 -PathArtifactId $env:PATH_ARTIFACT_ID -ProductArtifactId $env:PRODUCT_ARTIFACT_ID',
    "success() && steps.record.outcome == 'success'", 'name: release-${{ inputs.target }}', 'if-no-files-found: error'
)
if ($native.Contains('steps.lifecycle.outputs.progress_observed') -or $native.Contains('windows-msi-progress-')) {
    throw 'Optional progress snapshots cannot gate or substitute for release evidence.'
}
'PASS: independent controls, portable admission, separate Path and Product proofs, mandatory release handoff.'
