#Requires -Version 7.5
# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

$ErrorActionPreference = 'Stop'
$root = Join-Path $PSScriptRoot '../..'
$release = Get-Content -Raw -LiteralPath (Join-Path $root '.github/workflows/release.yml')
$windows = Get-Content -Raw -LiteralPath (Join-Path $root '.github/workflows/release-windows.yml')
$execute = Get-Content -Raw -LiteralPath (Join-Path $root '.github/workflows/release-windows-execute.yml')

function Get-MsiWorkflowJob([string] $Workflow, [string] $Name) {
    $pattern = '(?ms)^  ' + [regex]::Escape($Name) + ':[ \t]*(?:#[^\r\n]*)?\r?\n.*?(?=^  [A-Za-z0-9_-]+:[ \t]*(?:#[^\r\n]*)?\r?$|\z)'
    $match = [regex]::Match($Workflow, $pattern)
    if (!$match.Success) { throw "Expected job $Name." }
    return $match.Value
}

function Assert-MsiPulseContains([string] $Text, [string[]] $Fragments) {
    foreach ($fragment in $Fragments) {
        if (!$Text.Contains($fragment)) { throw "The MSI pulse workflow lost: $fragment" }
    }
}

$ordinary = Get-MsiWorkflowJob $release 'windows'
$manual = Get-MsiWorkflowJob $release 'windows-offhost-status'
$collector = Get-MsiWorkflowJob $release 'windows-offhost-status-summary'
$producer = Get-MsiWorkflowJob $windows 'build'
$delegate = Get-MsiWorkflowJob $windows 'verify'
$consumer = Get-MsiWorkflowJob $execute 'verify'
$writes = [regex]::Matches(($release + $windows + $execute), '(?m)^\s+statuses: write\s*$')
if ($writes.Count -ne 1 -or !$manual.Contains('statuses: write') -or
    $ordinary.Contains('statuses:') -or $producer.Contains('statuses:') -or
    $collector.Contains('statuses: write') -or $delegate.Contains('permissions:') -or $consumer.Contains('permissions:') -or
    $windows -match '(?m)^permissions:' -or $execute -match '(?m)^permissions:') {
    throw 'Only the trusted manual native caller can grant status-write permission to its consumer.'
}
$workflowFiles = @(Get-ChildItem -LiteralPath (Join-Path $root '.github/workflows') -File -Filter '*.yml')
foreach ($boundary in @(
    @{ template='release-windows.yml'; caller='release.yml'; count=2 },
    @{ template='release-windows-execute.yml'; caller='release-windows.yml'; count=1 }
)) {
    $uses = 'uses: ./.github/workflows/' + $boundary.template
    $matches = @($workflowFiles | Select-String -SimpleMatch $uses)
    if ($matches.Count -ne $boundary.count -or @($matches | Where-Object Filename -cne $boundary.caller).Count -ne 0) {
        throw 'A reusable Windows workflow acquired an unreviewed permission ceiling.'
    }
}

Assert-MsiPulseContains $ordinary @('contents: read','!inputs.windows-msi-status-pulse')
Assert-MsiPulseContains $producer @('contents: read')
Assert-MsiPulseContains $manual @(
    "github.event_name == 'workflow_dispatch'", "github.repository == 'p4kx-org/p4kx'",
    "github.ref == 'refs/heads/codex/msi-offhost-diagnostic'",
    'inputs.windows-only && inputs.windows-msi-deferred-finish && inputs.windows-msi-status-pulse',
    'uses: ./.github/workflows/release-windows.yml',
    'windows-msi-deferred-finish: true', 'windows-msi-status-pulse: true'
)
Assert-MsiPulseContains $delegate @(
    'uses: ./.github/workflows/release-windows-execute.yml',
    'windows-msi-status-pulse: ${{ inputs.windows-msi-status-pulse }}'
)
Assert-MsiPulseContains $collector @(
    'needs: windows-offhost-status', 'statuses: read',
    "needs.windows-offhost-status.result != 'skipped'",
    'Write-P4kxMsiOffhostStatusSummary'
)
foreach ($workflow in @($release,$windows,$execute)) {
    if ($workflow -cnotmatch '(?m)^      windows-msi-status-pulse:\r?\n(?:(?:        [^\r\n]+)\r?\n)*?        default: false\r?$') {
        throw 'Every workflow call must leave the diagnostic disabled by default.'
    }
}

$pulseStep = [regex]::Match($consumer, '(?ms)^      - name: Arm independent MSI status pulses\r?\n.*?(?=^      - name:)').Value
Assert-MsiPulseContains $pulseStep @(
    'inputs.windows-msi-status-pulse', "github.event_name == 'workflow_dispatch'",
    "github.repository == 'p4kx-org/p4kx'", "github.ref == 'refs/heads/codex/msi-offhost-diagnostic'",
    'uses: ./.github/actions/msi-offhost-status', 'P4KX_MSI_STATUS_TOKEN: ${{ github.token }}'
)
if ([regex]::Matches($consumer, '(?m)^\s+P4KX_MSI_STATUS_TOKEN:').Count -ne 1 -or
    $consumer.IndexOf($pulseStep, [StringComparison]::Ordinal) -gt
    $consumer.IndexOf('id: msi-budget', [StringComparison]::Ordinal)) {
    throw 'The pulse token must stay in the exact pre-launch step.'
}
Assert-MsiPulseContains $consumer @(
    'MSI_STATUS_DISPATCH: ${{ github.event.inputs.windows-msi-status-pulse }}',
    '$env:MSI_STATUS_DISPATCH -cne ''true''',
    '$env:DEFER_MSI_FINISH -cne ''true''',
    'id: msi-deferred-finish', 'id: msi-launch'
)
$publish = Get-MsiWorkflowJob $release 'publish'
if ($publish.Contains('windows-offhost-status') -or !$publish.Contains("github.ref_type == 'tag'")) {
    throw 'The MSI diagnostics must stay out of tagged publication.'
}
Write-Host 'Independent MSI status-pulse workflow contracts passed.'
