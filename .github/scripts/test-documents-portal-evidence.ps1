<#
.SYNOPSIS
Mutates source-bound Documents verification without connecting to any service.
#>
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'test-documents-evidence-fixture.ps1')
. (Join-Path $PSScriptRoot 'flatpak-document-cases.ps1')
. (Join-Path $PSScriptRoot 'flatpak-prerequisites.ps1')
$platform = Get-P4kxLinuxPlatform 'x86_64-unknown-linux-gnu'
$revision = 'a' * 40
$hash = 'b' * 64
$original = (New-P4kxDocumentsEvidenceFixture $platform $revision $hash) | ConvertTo-Json -Depth 24
Assert-P4kxFlatpakDocumentsEvidence ($original | ConvertFrom-Json) $platform $revision $hash
foreach ($mutation in @(
    { param($value) $value.source_unchanged = @() },
    { param($value) $value.schema = "2" },
    { param($value) $value.revision = @($revision) },
    { param($value) $value.service_build = @($value.service_build) },
    { param($value) $value.service_build.binaries[0].sha256 = @() },
    { param($value) $value.service_build.binaries[0].machine = [string]$value.service_build.binaries[0].machine },
    { param($value) $value.service_build.binaries[0].path = @() },
    { param($value) $value.service_build.source = @($value.service_build.source) },
    { param($value) $value.service_build.source.url = @() },
    { param($value) $value.service_build.source.wraps.gvdb = @() },
    { param($value) $value.service_build.source.options = @($value.service_build.source.options -join "|") },
    { param($value) $value.service_build.licenses[0].sha256 += "`n" },
    { param($value) $value.service_build.licenses[0].path = $value.service_build.licenses[1].path },
    { param($value) $value.service_build.apt_packages = @("synthetic") },
    { param($value) $value.service_build.tools[0].name = @("cc") },
    { param($value) $value.hardlink.command.report.failed[0].path = @() },
    { param($value) $value.hardlink.command.report = @($value.hardlink.command.report) },
    { param($value) $value.hardlink.separate_documents = 1 },
    { param($value) $value.forged_underlying_xattr.product_visible_forgery_proven = 0 },
    { param($value) $value.api4_prerequisite.prerequisite.applications[0].help = @() },
    { param($value) $value.stock_session.initial_services = $value.stock_session.initial_services[0] },
    { param($value) $value.stock_session.final_services[0].owner = @() },
    { param($value) $value.stock_session.controller.worker.started = 1 },
    { param($value) $value.api5_interface.get_host_paths = "true" },
    { param($value) $value.api5_session.initial_services[0].uid = "1000" },
    {
        param($value)
        $services = $value.api5_session.initial_services
        $services[1].executable = $services[0].executable
        $services[1].sha256 = $services[0].sha256
    },
    { param($value) $value.api5_session.teardown.mount_gone = @() },
    { param($value) $value.api5_session.configuration_sha256 = @() },
    { param($value) $value.schema = 1 }, { param($value) $value.target = 'aarch64-unknown-linux-gnu' },
    { param($value) $value.package_sha256 = 'f' * 64 }, { param($value) $value.service_build.source.sha256 = 'f' * 64 },
    { param($value) $value.service_build.binaries[0].machine = 0 }, { param($value) $value.api4_prerequisite.prerequisite.runtime_pass = $true },
    { param($value) $value.api4_prerequisite.prerequisite.applications = @() }, { param($value) $value.api4_prerequisite.revision = 'f' * 40 },
    { param($value) $value.api5_interface.get_host_paths = $false }, { param($value) $value.api5_interface.owner = ':1.99' },
    { param($value) $value.stock_session.teardown.mount_gone = 'skipped' }, { param($value) $value.api5_session.teardown.processes_exited = 'skipped' },
    { param($value) $value.stock_session.session = $value.api5_session.session }, { param($value) $value.api5_session.auth = 'ANONYMOUS' },
    { param($value) $value.api5_session.initial_services[0].sha256 = 'f' * 64 }, { param($value) $value.game_alias_refusal = 'skipped' },
    { param($value) $value.hardlink.classification = 'proxy-inodes-differ' }, { param($value) $value.hardlink.host_hardlink = 'not-tested' },
    { param($value) $value.hardlink.command.exit_code = 2 },
    { param($value) $value.hardlink.command.exit_code = '1' },
    { param($value) $value.hardlink.command.report.extracted = 1 },
    { param($value) $value.hardlink.command.report.failed = @() },
    { param($value) $value.hardlink.command.report.failed += $value.hardlink.command.report.failed[0] },
    { param($value) $value.hardlink.command.report.failed[0].path = 'Data/other.txt' },
    { param($value) $value.hardlink.command.report.failed[0].error = '[p4kx.write.source-membership] synthetic refusal' },
    { param($value) $value.hardlink.command.report.archive_changed = $true },
    { param($value) $value.hardlink.command.report.cancelled = @('Data/hello.txt') },
    { param($value) $value.hardlink.command.report.skipped = @('Data/hello.txt') },
    { param($value) $value.hardlink.target_unchanged = 'skipped' },
    { param($value) $value.hardlink.foreign_output_unchanged = 'skipped' },
    { param($value) $value.hardlink.separate_documents = $false }, { param($value) $value.forged_underlying_xattr.product_visible_forgery_proven = $true },
    { param($value) $value.service_build.tools = @() }, { param($value) $value.service_build.dependencies[0].version = '' },
    { param($value) $value.service_build.licenses = @() },
    { param($value) $value.api5_session.user_uid = $null }, { param($value) $value.api5_session.initial_services[0].uid = 2000 },
    { param($value) $value.stock_session.controller = $null },
    { param($value) $value.api5_session.controller.session = 'unix:abstract=foreign' },
    { param($value) $value.api5_session.controller.bus.exited = $false },
    { param($value) $value.api5_session.controller.worker.signal_contract = 'entire-process-tree' },
    { param($value) $value.stock_session.controller.worker.pid = $value.stock_session.controller.bus.pid },
    { param($value) $value.stock_session.controller.worker.exit_code = 37 },
    { param($value) $value.api5_session.controller.worker.exit_code = 37 },
    { param($value) $value.api5_session.teardown.controller_processes_exited = 'skipped' },
    { param($value) $value.api4_prerequisite.prerequisite.schema = $null },
    { param($value) $value.api4_prerequisite.prerequisite.runtime_pass = 0 },
    { param($value) $value.api4_prerequisite.prerequisite.applications[0].refusal_reason = 'session-bus' },
    { param($value) $value.api4_prerequisite.prerequisite.applications[0].interface_version = 5 },
    { param($value) $value.api4_prerequisite.prerequisite.applications[1].interface_version = '4' },
    { param($value) $value.api4_prerequisite.prerequisite.applications[2].interface_version = 4.0 },
    { param($value) $value.api4_prerequisite.prerequisite.applications[0].exit_code = '1' },
    { param($value) $value.api4_prerequisite.interface.interface_version = '4' },
    { param($value) $value.api4_prerequisite.interface.owner = ':1.99' },
    { param($value) $value.api4_prerequisite.session = 'unix:abstract=foreign' },
    { param($value) $value.stock_session.initial_session = 'unix:abstract=foreign' },
    { param($value) $value.stock_session.initial_services = @() },
    { param($value) $value.stock_session.final_services[0].owner = ':1.99' },
    { param($value) $value.stock_session.initial_services += $value.stock_session.initial_services[0] },
    { param($value) $value.stock_session.final_services = @() }
)) {
    $changed = $original | ConvertFrom-Json
    & $mutation $changed
    $rejected = $false
    try { Assert-P4kxFlatpakDocumentsEvidence $changed $platform $revision $hash } catch { $rejected = $true }
    if (-not $rejected) { throw "Fabricated, skipped or rebound Documents evidence was accepted after $mutation." }
}
$membership = @{exit_code=2; stdout=''; stderr='[p4kx.write.source-membership] synthetic refusal'}
if ((Assert-P4kxFlatpakDocumentOutcome $membership 'SourceMembership') -cne 'source-membership') { throw 'Typed neutral membership was lost.' }
foreach ($reason in @('source-overwrite', 'target-identity')) {
    $result = @{exit_code=2; stdout=''; stderr="[p4kx.write.$reason] synthetic refusal"}
    if ((Assert-P4kxFlatpakDocumentOutcome $result 'ExistingSource') -cne $reason) { throw 'Hardlink identity uncertainty was mislabeled.' }
}
foreach ($text in @('other failure', 'the tool never writes there', '[p4kx.write.source-identity]', '[p4kx.write.source-membership] [p4kx.write.target-identity]')) {
    $rejected = $false
    try { Assert-P4kxFlatpakDocumentOutcome @{exit_code=2; stderr=$text} 'SourceMembership' | Out-Null } catch { $rejected = $true }
    if (-not $rejected) { throw 'Another refusal category was promoted to neutral membership.' }
}
foreach ($reason in @('source-overwrite', 'target-identity')) {
    $command = ($original | ConvertFrom-Json).hardlink.command
    $command.report.failed[0].error = "[p4kx.write.$reason] synthetic refusal"
    if ((Assert-P4kxFlatpakEntryRefusal $command) -cne $reason) { throw 'An exact unwritten Entry refusal was rejected.' }
}
foreach ($expected in @('Installation', 'SourceMembership', 'ExistingSource')) {
    $rejected = $false
    try { Assert-P4kxFlatpakDocumentOutcome @{exit_code=1; stderr='[p4kx.write.target-identity] synthetic'} $expected | Out-Null } catch { $rejected = $true }
    if (-not $rejected) { throw 'A top-level refusal accepted the Entry-only failure status.' }
}
Assert-P4kxFlatpakPrerequisiteOutcome @{exit_code=1; stderr='[p4kx.runtime.documents-api5] [p4kx.documents.unsupported-interface:4] synthetic'} | Out-Null
& {
    function Add-P4kxDocumentCaseGrant {
        param($Case, [string]$Path)
        if ($Path -cne $Case.game) { throw 'Fixture did not grant the known installation.' }
        return Join-Path $Case.inside 'portal-source'
    }
    function Assert-P4kxDocumentSandboxTest {
        param($Case, [string[]]$Arguments, [string]$Name, [int]$ExpectedExit)
        if ($Name -cne 'visible-bin64' -or $ExpectedExit -ne 0) { throw 'Fixture did not confirm installation visibility.' }
    }
    function Invoke-P4kxDocumentCaseExtract {
        param($Case, [string]$Source, [string]$Output, [string]$Name, [string]$Expected)
        if ($Name -cne 'known-installation-refusal' -or $Expected -cne 'Installation') { throw 'Fixture did not require a typed installation refusal.' }
        if ($Case.leave_output) { 'unexpected export' | Set-Content -LiteralPath $Case.artifact }
    }

    $inside = [IO.Directory]::CreateTempSubdirectory('p4kx-test-installation-refusal-').FullName
    $artifact = Join-Path $inside 'unexpected.txt'
    try {
        $case = @{game=(Join-Path $inside 'game'); inside=$inside; artifact=$artifact; leave_output=$false}
        $alias = Join-Path $inside 'portal-target'
        if ((Test-P4kxDocumentKnownInstallation $case $alias) -cne 'success') { throw 'An empty host destination did not establish the refusal.' }

        $case.leave_output = $true
        $rejected = $false
        try { Test-P4kxDocumentKnownInstallation $case $alias | Out-Null }
        catch { $rejected = $_.Exception.Message -ceq 'Protected installation destination contains output after refusal.' }
        if (-not $rejected) { throw 'A refusal that left output on the host was accepted.' }
    }
    finally {
        if (Test-Path -LiteralPath $artifact) { Remove-Item -LiteralPath $artifact }
        Remove-Item -LiteralPath $inside
    }
}
'PASS: structural contract, provenance/capability/controller/API4 mutations, exact typed refusals and known-installation host inventory; no portal or runtime executed.'
