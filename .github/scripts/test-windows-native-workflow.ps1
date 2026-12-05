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

$release = Get-Content -Raw -LiteralPath (Join-Path $workflows 'release.yml')
$action = Get-Content -Raw -LiteralPath (Join-Path $workflows '../actions/windows-gui-repeat/action.yml')
Assert-Ordered $release @(
    '      windows-gui-repeat:', 'type: boolean', 'default: false', 'required: false',
    '|| inputs.windows-gui-repeat', 'GUI_REPEAT: ${{ inputs.windows-gui-repeat }}',
    'if ($env:GUI_REPEAT -eq ''true'' -and (',
    '$env:GITHUB_EVENT_NAME -ne ''workflow_dispatch''', '$env:GITHUB_REF_TYPE -ne ''branch''',
    '$env:WINDOWS_ONLY -ne ''true''', '$env:LINUX_ONLY', '$env:OBSERVATION_ONLY',
    '$env:MSI_COMPARISON', '$env:MSI_SOURCE_RUN', '$env:PRELUDE_LAST', '$env:DEFER_MSI_FINISH',
    'throw ''GUI repetition requires an exclusive Windows-only branch dispatch'
)
Assert-Ordered $release @(
    '  windows-gui-summary:', 'needs: windows', 'if: always() && !cancelled()', '&& inputs.windows-only && inputs.windows-gui-repeat',
    'runs-on: ubuntu-24.04', 'test-windows-gui-repeat-summary.ps1', 'uses: actions/download-artifact@',
    'pattern: windows-gui-repeat-${{ github.run_attempt }}-*', 'merge-multiple: false', 'digest-mismatch: error',
    'if: always() && !cancelled()', 'windows-gui-repeat-summary.ps1 -Directory'
)
$scope = [regex]::Match($release, '(?ms)^      - name: Validate manual package scope\r?\n.*?^        run: \|\r?\n(?<script>.*?)(?=^      - )')
if (!$scope.Success) { throw 'Missing dispatch validation.' }
$validate = [scriptblock]::Create($scope.Groups['script'].Value)
$valid = @{
    GUI_REPEAT='true'; GITHUB_EVENT_NAME='workflow_dispatch'; GITHUB_REF_TYPE='branch'
    WINDOWS_ONLY='true'; LINUX_ONLY='false'; OBSERVATION_ONLY='false'
    MSI_COMPARISON='false'; MSI_SOURCE_RUN=''; PRELUDE_LAST='false'; DEFER_MSI_FINISH='false'
}
$conflicts = @{
    GITHUB_EVENT_NAME='pull_request'; GITHUB_REF_TYPE='tag'; WINDOWS_ONLY='false'; LINUX_ONLY='true'
    OBSERVATION_ONLY='true'; MSI_COMPARISON='true'; MSI_SOURCE_RUN='123'; PRELUDE_LAST='true'; DEFER_MSI_FINISH='true'
}
$saved = @{}
try {
    foreach ($key in $valid.Keys) {
        $saved[$key] = [Environment]::GetEnvironmentVariable($key)
        [Environment]::SetEnvironmentVariable($key, $valid[$key])
    }
    & $validate
    foreach ($key in $conflicts.Keys) {
        [Environment]::SetEnvironmentVariable($key, $conflicts[$key])
        try {
            & $validate
            throw "Unexpected GUI comparison with conflicting $key."
        } catch {
            if ($_.Exception.Message -cne 'GUI repetition requires an exclusive Windows-only branch dispatch.') { throw }
        } finally {
            [Environment]::SetEnvironmentVariable($key, $valid[$key])
        }
    }
} finally {
    foreach ($key in $saved.Keys) { [Environment]::SetEnvironmentVariable($key, $saved[$key]) }
}

$repeat = [regex]::Match($native, '(?ms)^  gui-repeat:\r?\n.*?(?=^  \S+:)').Value
Assert-Ordered $repeat @(
    "if: github.event_name == 'workflow_dispatch' && github.ref_type == 'branch' && github.event.inputs.windows-only == 'true' && github.event.inputs.windows-gui-repeat == 'true'",
    'runs-on: ${{ inputs.runner }}', 'timeout-minutes: 25', 'fail-fast: false',
    'mode: [default, dx12, visual]', '- *checkout', '- *task', '- *download', '- *retry', '- *select', '- *admit'
)
$launches = [regex]::Matches($repeat, '(?m)^        uses: \./\.github/actions/windows-gui-repeat\r?\n        timeout-minutes: 5\r?\n        with:\r?\n          mode: \$\{\{ matrix.mode \}\}\r?\n          index: ''([1-5])''\r?$')
if ((($launches | ForEach-Object { $_.Groups[1].Value }) -join ',') -cne '1,2,3,4,5') {
    throw 'Each diagnostic host must exercise five ordered, bounded starts.'
}
if (($repeat + $action) -match 'continue-on-error:|outputs:|name: release-|installer-check|record-windows-release-runtime|gh release') {
    throw 'GUI diagnostics cannot emit package results or ignore errors.'
}
$identity = 'windows-gui-repeat-${{ github.run_attempt }}-${{ env.P4KX_TARGET }}-${{ inputs.mode }}-${{ inputs.index }}'
$directory = '${{ env.P4KX_PACKAGE_TASK }}/gui-repeat/evidence/${{ inputs.index }}'
Assert-Ordered $action @(
    '-Phase prepare', 'uses: actions/upload-artifact@', "name: $identity-before",
    "path: $directory-before.json", 'if-no-files-found: error', 'id: launch', '-Phase run',
    "if: always() && (steps.launch.outcome == 'success' || steps.launch.outcome == 'failure')",
    'uses: actions/upload-artifact@', "name: $identity-after", "path: $directory-after.json", 'if-no-files-found: error'
)
if ([regex]::Matches($action, 'uses: actions/upload-artifact@').Count -ne 2) {
    throw 'Only the two bounded observations may be uploaded.'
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
Assert-Ordered $entry @('uses: ./.github/workflows/release-windows-native.yml', 'msi-version: ${{ inputs.msi-version }}')
Assert-Ordered $native @('MSI_VERSION: ${{ inputs.msi-version }}', 'check-msi-existing-folder.ps1')
$existingFolder = Get-Content -Raw -LiteralPath (Join-Path $PSScriptRoot 'check-msi-existing-folder.ps1')
Assert-Ordered $existingFolder @('-Version $env:VERSION -Package msi', 'Assert-P4kxMsiMetadata $current $platform $env:MSI_VERSION $upgrade',
    '$stages = @(Invoke-P4kxExistingFolderChecks', 'manifests=$admitted; stages=$stages',
    '$digests = Confirm-P4kxWindowsPackageInputs', 'New-P4kxWindowsPortableProof', '-ExistingFolder $folderProof')
if ([regex]::Matches($native, 'runs-on: \$\{\{ inputs.runner \}\}').Count -ne 5) { throw 'Each check needs its own native runner.' }
if ([regex]::Matches($native, 'continue-on-error:').Count -ne 1) { throw 'Only the first bundle download has a retry.' }
Assert-Ordered $native @(
    '  controls:', "if: github.event_name != 'workflow_dispatch' || github.event.inputs.windows-gui-repeat != 'true'", 'windows-package-controls.ps1', 'test-msi-existing-folder.ps1', 'test-msi-foreground.ps1', 'test-msi-foreground.ps1 -PathHandoff', 'node --test .github/actions/msi-foreground/foreground.test.mjs',
    '  portable:', "if: github.event_name != 'workflow_dispatch' || github.event.inputs.windows-gui-repeat != 'true'", 'receipt: ${{ steps.receipt.outputs.artifact-id }}',
    '- &download', 'continue-on-error: true', 'pattern: windows-build-*-pc-windows-msvc', 'digest-mismatch: error',
    '- &retry', "steps.windows-input-download.outcome == 'failure'", 'pattern: windows-build-*-pc-windows-msvc', 'digest-mismatch: error',
    '- &select', 'steps.windows-input-download.outputs.download-path || steps.windows-input-retry.outputs.download-path',
    '- &admit', 'Confirm-P4kxWindowsPackageInputs', '-ValidateArchive -PackagedRuntime',
    'windows-portable-smoke.ps1', 'check-msi-existing-folder.ps1', '- id: receipt', 'if-no-files-found: error',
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
if ($native -cnotmatch '(?m)^      - name: Verify MSI rollback and uninstall in existing profile folders\r?\n        timeout-minutes: 6\r?\n        run: \.github/scripts/check-msi-existing-folder\.ps1\r?\n      - ') {
    throw 'The bounded existing-folder check must run unconditionally before portable admission.'
}
if ($native.Contains('steps.lifecycle.outputs.progress_observed') -or $native.Contains('windows-msi-progress-')) {
    throw 'Optional progress snapshots cannot gate or substitute for release evidence.'
}
'PASS: independent controls, portable admission, separate Path and Product proofs, mandatory release handoff.'
