# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

param([string]$Repository=(Split-Path (Split-Path $PSScriptRoot -Parent) -Parent))
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'msi-feedback-chain-binding.ps1')

function Assert-RouteRefused([scriptblock]$Operation, [string]$Case) {
    try { & $Operation | Out-Null } catch { return }
    throw "Unexpected probe admission for $Case."
}

$releasePath = '.github/workflows/release.yml'
$release = Get-Content -Raw -LiteralPath (Join-Path $Repository $releasePath)
$cases = @(
    @{experiment='literal'; label='fuse'; file='msi-feedback-probe.yml'; mode='timeout'}
    @{experiment='chain'; label='chain'; file='msi-feedback-chain-probe.yml'; mode='outer-runner'}
)
$saved = $env:P4KX_MSI_PROBE_RELEASE_CONTROL
try {
    foreach ($case in $cases) {
        $path = ".github/workflows/$($case.file)"
        $workflow = Get-Content -Raw -LiteralPath (Join-Path $Repository $path)
        $caller = "Intentional Windows $($case.label) timeout"
        $job = [regex]::Match($release, "(?ms)^  windows-$($case.label)-control:\r?\n.*?(?=^  \w)").Value
        foreach ($item in "name: $caller", "uses: ./$path", 'contents: read', 'actions: read', 'checks: read',
            "if: github.event_name == 'workflow_dispatch' && inputs.windows-observation-control-only",
            'release-control: ${{ inputs.windows-observation-control-only }}') {
            if (!$job.Contains($item)) { throw "Missing explicit Release probe admission $item." }
        }
        $prefix = "MSI feedback $($case.label)"
        if ($workflow -cnotmatch '(?m)^on:\r?\n  workflow_dispatch:\r?\n  workflow_call:\r?$' -or
            $workflow.Contains('pull_request') -or !$workflow.Contains("name: $prefix (") -or
            !$workflow.Contains("inputs.release-control && 'true' || 'false'") -or
            !$workflow.Contains('digest-mismatch: error') -or !$workflow.Contains('verify-msi-feedback-run.ps1')) {
            throw 'Timeout probes require manual entry, exact job names and service verification.'
        }
        $target = 'x86_64-pc-windows-msvc'
        foreach ($called in $false, $true) {
            $env:P4KX_MSI_PROBE_RELEASE_CONTROL = $called.ToString().ToLowerInvariant()
            $route = Get-P4kxMsiProbeRoute $case.experiment
            $run = @{id=42; run_attempt=2; event='workflow_dispatch'; path=$(if ($called) { $releasePath } else { $path })}
            $direct = "$prefix ($target, $($case.mode))"
            $nested = "$caller / $direct"
            $valid = @{name=$(if ($called) { $nested } else { $direct }); status='completed'; run_id=42; run_attempt=2; id=23}
            $wrong = $valid.Clone()
            $wrong.name = if ($called) { $direct } else { $nested }
            $found = Get-P4kxMsiProbeJob $route $run @($valid,$wrong) $target $case.mode
            if ($found.name -cne $valid.name) { throw 'Probe job did not match its exact manual route.' }
            Assert-RouteRefused { Get-P4kxMsiProbeJob $route $run @($wrong) $target $case.mode } 'wrong prefix'
            Assert-RouteRefused { Get-P4kxMsiProbeJob $route $run @($valid,$valid) $target $case.mode } 'duplicate jobs'
            $wrong = $valid.Clone()
            $wrong.run_attempt = 1
            Assert-RouteRefused { Get-P4kxMsiProbeJob $route $run @($wrong) $target $case.mode } 'older attempt'
            $run.event = 'pull_request'
            Assert-RouteRefused { Get-P4kxMsiProbeJob $route $run @($valid) $target $case.mode } 'PR event'
            $run.event = 'workflow_dispatch'
            $run.path = if ($called) { $path } else { $releasePath }
            Assert-RouteRefused { Get-P4kxMsiProbeJob $route $run @($valid) $target $case.mode } 'wrong workflow'
            $sources = @(if ($case.experiment -ceq 'chain') { Get-P4kxMsiChainSources } else { Get-P4kxLiteralMsiProbeSources })
            if (($sources.name -ccontains $releasePath) -ne $called -or $sources.name -cnotcontains $path) {
                throw 'Probe source inventory differs from the original workflow route.'
            }
            $copy = $sources | ConvertTo-Json | ConvertFrom-Json -AsHashtable
            Assert-P4kxMsiProbeSources $copy $sources
            $copy[0].sha256 = '0' * 64
            Assert-RouteRefused { Assert-P4kxMsiProbeSources $copy $sources } 'changed source'
        }
    }
    Write-Output 'PASS direct and Release-dispatched manual probe identities and source bindings.'
} finally {
    $env:P4KX_MSI_PROBE_RELEASE_CONTROL = $saved
}
